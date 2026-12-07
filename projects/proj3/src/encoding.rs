use crate::batch::StringColumn;
use std::io::{self, ErrorKind};

fn invalid(message: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message.to_string())
}

fn put_varint(mut value: u64, output: &mut Vec<u8>) {
    while value >= 128 {
        output.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    output.push(value as u8);
}

fn get_varint(bytes: &[u8], position: &mut usize) -> io::Result<u64> {
    let mut result = 0u64;
    for shift in (0..=63).step_by(7) {
        let byte = *bytes
            .get(*position)
            .ok_or_else(|| invalid("truncated varint"))?;
        *position += 1;
        if shift == 63 && byte > 1 {
            return Err(invalid("invalid varint"));
        }
        result |= ((byte & 0x7f) as u64) << shift;
        if byte & 0x80 == 0 {
            return Ok(result);
        }
    }
    Err(invalid("varint is too long"))
}

pub fn encode_int64(values: &[i64]) -> Vec<u8> {
    let mut output = Vec::new();
    let mut previous = 0i64;
    for &value in values {
        let delta = value.wrapping_sub(previous);
        let zigzag = ((delta as u64) << 1) ^ ((delta >> 63) as u64);
        put_varint(zigzag, &mut output);
        previous = value;
    }
    output
}

pub fn decode_int64(bytes: &[u8], count: usize) -> io::Result<Vec<i64>> {
    let mut position = 0;
    let mut values = Vec::with_capacity(count);
    let mut previous = 0i64;
    for _ in 0..count {
        let zigzag = get_varint(bytes, &mut position)?;
        let delta = ((zigzag >> 1) as i64) ^ (-((zigzag & 1) as i64));
        let value = previous.wrapping_add(delta);
        values.push(value);
        previous = value;
    }
    if position != bytes.len() {
        return Err(invalid("extra bytes in INT64 column"));
    }
    Ok(values)
}

pub fn encode_boolean(values: &[bool]) -> Vec<u8> {
    let mut bytes = vec![0; values.len().div_ceil(8)];
    for (index, value) in values.iter().enumerate() {
        if *value {
            bytes[index / 8] |= 1 << (index % 8);
        }
    }
    bytes
}

pub fn decode_boolean(bytes: &[u8], count: usize) -> io::Result<Vec<bool>> {
    if bytes.len() != count.div_ceil(8) {
        return Err(invalid("wrong BOOLEAN column size"));
    }
    if count % 8 != 0 && !bytes.is_empty() && (bytes[bytes.len() - 1] >> (count % 8)) != 0 {
        return Err(invalid("nonzero padding bits"));
    }
    Ok((0..count)
        .map(|i| bytes[i / 8] & (1 << (i % 8)) != 0)
        .collect())
}

pub fn encode_varchar(values: &StringColumn) -> io::Result<Vec<u8>> {
    let mut raw = Vec::new();
    for index in 0..values.len() {
        let value = values.get(index).ok_or_else(|| invalid("invalid string"))?;
        let len = u32::try_from(value.len()).map_err(|_| invalid("string too long"))?;
        raw.extend_from_slice(&len.to_le_bytes());
        raw.extend_from_slice(value.as_bytes());
    }
    if raw.len() > u32::MAX as usize {
        return Err(invalid("VARCHAR block too large"));
    }
    Ok(lz4_flex::block::compress_prepend_size(&raw))
}

pub fn decode_varchar(bytes: &[u8], count: usize) -> io::Result<StringColumn> {
    let raw = lz4_flex::block::decompress_size_prepended(bytes)
        .map_err(|_| invalid("invalid LZ4 data"))?;
    let mut values = StringColumn::new();
    let mut position = 0usize;
    for _ in 0..count {
        let length_end = position
            .checked_add(4)
            .ok_or_else(|| invalid("invalid string length"))?;
        let size: [u8; 4] = raw
            .get(position..length_end)
            .ok_or_else(|| invalid("truncated string length"))?
            .try_into()
            .unwrap();
        position = length_end;
        let end = position
            .checked_add(u32::from_le_bytes(size) as usize)
            .ok_or_else(|| invalid("invalid string length"))?;
        let value = raw
            .get(position..end)
            .ok_or_else(|| invalid("truncated string"))?;
        values.push(std::str::from_utf8(value).map_err(|_| invalid("invalid UTF-8"))?);
        position = end;
    }
    if position != raw.len() {
        return Err(invalid("extra bytes in VARCHAR column"));
    }
    Ok(values)
}
