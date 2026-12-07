use crate::batch::{Batch, Column, ColumnSchema, DataType, BATCH_SIZE};
use crate::encoding;
use std::io::{self, ErrorKind, Read, Write};

const MAGIC: &[u8; 4] = b"ISDB";
const VERSION: u8 = 1;

fn invalid(message: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message.to_string())
}

fn read_u8<R: Read>(reader: &mut R) -> io::Result<u8> {
    let mut bytes = [0; 1];
    reader.read_exact(&mut bytes)?;
    Ok(bytes[0])
}

fn read_u16<R: Read>(reader: &mut R) -> io::Result<u16> {
    let mut bytes = [0; 2];
    reader.read_exact(&mut bytes)?;
    Ok(u16::from_le_bytes(bytes))
}

fn read_u32<R: Read>(reader: &mut R) -> io::Result<u32> {
    let mut bytes = [0; 4];
    reader.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn write_u32<W: Write>(writer: &mut W, value: usize) -> io::Result<()> {
    let value = u32::try_from(value).map_err(|_| invalid("size exceeds u32"))?;
    writer.write_all(&value.to_le_bytes())
}

pub struct FileWriter<W: Write> {
    writer: W,
    schema: Vec<ColumnSchema>,
}

impl<W: Write> FileWriter<W> {
    pub fn new(mut writer: W, schema: Vec<ColumnSchema>) -> io::Result<Self> {
        writer.write_all(MAGIC)?;
        writer.write_all(&[VERSION])?;
        write_u32(&mut writer, schema.len())?;
        for column in &schema {
            let name = column.name.as_bytes();
            let length = u16::try_from(name.len()).map_err(|_| invalid("column name too long"))?;
            writer.write_all(&length.to_le_bytes())?;
            writer.write_all(name)?;
            let kind = match column.data_type {
                DataType::Int64 => 1,
                DataType::Boolean => 2,
                DataType::Varchar => 3,
            };
            writer.write_all(&[kind])?;
        }
        Ok(Self { writer, schema })
    }

    pub fn write_batch(&mut self, batch: &Batch) -> io::Result<()> {
        if batch.row_count == 0
            || batch.row_count > BATCH_SIZE
            || batch.columns.len() != self.schema.len()
        {
            return Err(invalid("invalid batch shape"));
        }
        for (column, spec) in batch.columns.iter().zip(&self.schema) {
            if column.data_type() != spec.data_type || column.len() != batch.row_count {
                return Err(invalid("column does not match schema"));
            }
        }
        write_u32(&mut self.writer, batch.row_count)?;
        for column in &batch.columns {
            let bytes = match column {
                Column::Int64(values) => encoding::encode_int64(values),
                Column::Boolean(values) => encoding::encode_boolean(values),
                Column::Varchar(values) => encoding::encode_varchar(values)?,
            };
            write_u32(&mut self.writer, bytes.len())?;
            self.writer.write_all(&bytes)?;
        }
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<()> {
        write_u32(&mut self.writer, 0)?;
        self.writer.flush()
    }
}

pub struct FileReader<R: Read> {
    reader: R,
    pub schema: Vec<ColumnSchema>,
    finished: bool,
}

impl<R: Read> FileReader<R> {
    pub fn new(mut reader: R) -> io::Result<Self> {
        let mut magic = [0; 4];
        reader.read_exact(&mut magic)?;
        if &magic != MAGIC {
            return Err(invalid("invalid file signature"));
        }
        if read_u8(&mut reader)? != VERSION {
            return Err(invalid("unsupported file version"));
        }
        let count = read_u32(&mut reader)? as usize;
        if count > 100_000 {
            return Err(invalid("too many columns"));
        }
        let mut schema = Vec::with_capacity(count);
        for _ in 0..count {
            let name_len = read_u16(&mut reader)? as usize;
            let mut name = vec![0; name_len];
            reader.read_exact(&mut name)?;
            let name = String::from_utf8(name).map_err(|_| invalid("invalid column name"))?;
            let data_type = match read_u8(&mut reader)? {
                1 => DataType::Int64,
                2 => DataType::Boolean,
                3 => DataType::Varchar,
                _ => return Err(invalid("unknown column type")),
            };
            schema.push(ColumnSchema { name, data_type });
        }
        Ok(Self {
            reader,
            schema,
            finished: false,
        })
    }
}

impl<R: Read> Iterator for FileReader<R> {
    type Item = io::Result<Batch>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.finished {
            return None;
        }
        let result = (|| {
            let count = read_u32(&mut self.reader)? as usize;
            if count == 0 {
                self.finished = true;
                let mut tail = [0];
                if self.reader.read(&mut tail)? != 0 {
                    return Err(invalid("extra bytes after end of file"));
                }
                return Ok(None);
            }
            if count > BATCH_SIZE {
                return Err(invalid("batch is too large"));
            }
            let mut columns = Vec::with_capacity(self.schema.len());
            for spec in &self.schema {
                let length = read_u32(&mut self.reader)? as usize;
                let mut bytes = vec![0; length];
                self.reader.read_exact(&mut bytes)?;
                let column = match spec.data_type {
                    DataType::Int64 => Column::Int64(encoding::decode_int64(&bytes, count)?),
                    DataType::Boolean => Column::Boolean(encoding::decode_boolean(&bytes, count)?),
                    DataType::Varchar => Column::Varchar(encoding::decode_varchar(&bytes, count)?),
                };
                columns.push(column);
            }
            let batch = Batch::new(columns, count).map_err(|message| invalid(&message))?;
            Ok(Some(batch))
        })();
        match result {
            Ok(Some(batch)) => Some(Ok(batch)),
            Ok(None) => None,
            Err(error) => {
                self.finished = true;
                Some(Err(error))
            }
        }
    }
}
