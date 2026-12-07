pub const BATCH_SIZE: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataType {
    Int64,
    Boolean,
    Varchar,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnSchema {
    pub name: String,
    pub data_type: DataType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringColumn {
    data: Vec<u8>,
    offsets: Vec<usize>,
}

impl StringColumn {
    pub fn new() -> Self {
        Self {
            data: Vec::new(),
            offsets: vec![0],
        }
    }

    pub fn len(&self) -> usize {
        self.offsets.len() - 1
    }

    pub fn get(&self, row: usize) -> Option<&str> {
        let start = *self.offsets.get(row)?;
        let end = *self.offsets.get(row + 1)?;
        std::str::from_utf8(&self.data[start..end]).ok()
    }

    pub fn push(&mut self, value: &str) {
        self.data.extend_from_slice(value.as_bytes());
        self.offsets.push(self.data.len());
    }

    pub fn set(&mut self, row: usize, value: &str) -> Result<(), String> {
        if row >= self.len() {
            return Err("row out of bounds".into());
        }
        let start = self.offsets[row];
        let end = self.offsets[row + 1];
        self.data.splice(start..end, value.bytes());
        if value.len() >= end - start {
            let change = value.len() - (end - start);
            for offset in &mut self.offsets[row + 1..] {
                *offset += change;
            }
        } else {
            let change = end - start - value.len();
            for offset in &mut self.offsets[row + 1..] {
                *offset -= change;
            }
        }
        Ok(())
    }
}

impl Default for StringColumn {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Column {
    Int64(Vec<i64>),
    Boolean(Vec<bool>),
    Varchar(StringColumn),
}

impl Column {
    pub fn len(&self) -> usize {
        match self {
            Self::Int64(values) => values.len(),
            Self::Boolean(values) => values.len(),
            Self::Varchar(values) => values.len(),
        }
    }

    pub fn data_type(&self) -> DataType {
        match self {
            Self::Int64(_) => DataType::Int64,
            Self::Boolean(_) => DataType::Boolean,
            Self::Varchar(_) => DataType::Varchar,
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum ValueRef<'a> {
    Int64(i64),
    Boolean(bool),
    Varchar(&'a str),
}

pub enum Value {
    Int64(i64),
    Boolean(bool),
    Varchar(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub columns: Vec<Column>,
    pub row_count: usize,
}

impl Batch {
    pub fn new(columns: Vec<Column>, row_count: usize) -> Result<Self, String> {
        if row_count > BATCH_SIZE {
            return Err("batch is too large".into());
        }
        if columns.iter().any(|column| column.len() != row_count) {
            return Err("columns have different lengths".into());
        }
        Ok(Self { columns, row_count })
    }

    pub fn get(&self, row: usize, column: usize) -> Option<ValueRef<'_>> {
        if row >= self.row_count {
            return None;
        }
        match self.columns.get(column)? {
            Column::Int64(values) => Some(ValueRef::Int64(values[row])),
            Column::Boolean(values) => Some(ValueRef::Boolean(values[row])),
            Column::Varchar(values) => Some(ValueRef::Varchar(values.get(row)?)),
        }
    }

    pub fn set(&mut self, row: usize, column: usize, value: Value) -> Result<(), String> {
        if row >= self.row_count {
            return Err("row out of bounds".into());
        }
        match (self.columns.get_mut(column), value) {
            (Some(Column::Int64(values)), Value::Int64(value)) => values[row] = value,
            (Some(Column::Boolean(values)), Value::Boolean(value)) => values[row] = value,
            (Some(Column::Varchar(values)), Value::Varchar(value)) => values.set(row, &value)?,
            (None, _) => return Err("column out of bounds".into()),
            _ => return Err("wrong value type".into()),
        }
        Ok(())
    }
}
