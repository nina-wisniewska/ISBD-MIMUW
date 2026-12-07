use proj3::batch::{
    Batch, Column, ColumnSchema, DataType, StringColumn, Value, ValueRef, BATCH_SIZE,
};
use proj3::{
    encoding,
    format::{FileReader, FileWriter},
    metrics::Metrics,
};
use std::io::Cursor;

fn schema() -> Vec<ColumnSchema> {
    vec![
        ColumnSchema {
            name: "num".into(),
            data_type: DataType::Int64,
        },
        ColumnSchema {
            name: "flag".into(),
            data_type: DataType::Boolean,
        },
        ColumnSchema {
            name: "text".into(),
            data_type: DataType::Varchar,
        },
    ]
}

fn batch(count: usize) -> Batch {
    let mut strings = StringColumn::new();
    for i in 0..count {
        strings.push(if i % 2 == 0 { "zażółć @!" } else { "" });
    }
    Batch::new(
        vec![
            Column::Int64((0..count).map(|i| i as i64 - 100).collect()),
            Column::Boolean((0..count).map(|i| i % 2 == 0).collect()),
            Column::Varchar(strings),
        ],
        count,
    )
    .unwrap()
}

#[test]
fn roundtrip() {
    let original = batch(BATCH_SIZE);
    let second = batch(3);
    let mut buffer = Vec::new();
    let mut writer = FileWriter::new(&mut buffer, schema()).unwrap();
    writer.write_batch(&original).unwrap();
    writer.write_batch(&second).unwrap();
    writer.finish().unwrap();

    let reader = FileReader::new(Cursor::new(buffer)).unwrap();
    assert_eq!(reader.schema, schema());
    let loaded: Vec<_> = reader.map(Result::unwrap).collect();
    assert_eq!(loaded, vec![original, second]);
}

#[test]
fn integer_encoding() {
    let values = [i64::MIN, i64::MAX, -1, 0, 1, 100, -200];
    let encoded = encoding::encode_int64(&values);
    assert_eq!(
        encoding::decode_int64(&encoded, values.len()).unwrap(),
        values
    );
    assert_eq!(encoding::encode_int64(&[0, 1, 2]), vec![0, 2, 2]);
}

#[test]
fn boolean_encoding() {
    let values = [true, false, true, true, false, false, false, false, true];
    let encoded = encoding::encode_boolean(&values);
    assert_eq!(encoded, vec![13, 1]);
    assert_eq!(
        encoding::decode_boolean(&encoded, values.len()).unwrap(),
        values
    );
}

#[test]
fn varchar_encoding() {
    let mut original = StringColumn::new();
    let long = "long text ".repeat(100);
    for value in ["", "abc", "żółw", long.as_str()] {
        original.push(value);
    }
    let encoded = encoding::encode_varchar(&original).unwrap();
    assert_eq!(encoding::decode_varchar(&encoded, 4).unwrap(), original);
}

#[test]
fn batch_access() {
    let mut b = batch(2);
    assert_eq!(b.get(0, 0), Some(ValueRef::Int64(-100)));
    b.set(0, 0, Value::Int64(7)).unwrap();
    b.set(0, 2, Value::Varchar("new".into())).unwrap();
    b.set(1, 2, Value::Varchar("a longer value".into()))
        .unwrap();
    assert_eq!(b.get(0, 0), Some(ValueRef::Int64(7)));
    assert_eq!(b.get(0, 2), Some(ValueRef::Varchar("new")));
    assert_eq!(b.get(1, 2), Some(ValueRef::Varchar("a longer value")));
    assert!(b.set(0, 0, Value::Boolean(false)).is_err());
    assert!(Batch::new(vec![Column::Int64(vec![1])], 2).is_err());
    assert!(Batch::new(vec![], BATCH_SIZE + 1).is_err());
}

#[test]
fn metrics() {
    let mut strings = StringColumn::new();
    strings.push("abc");
    strings.push("zaż");
    let b = Batch::new(
        vec![
            Column::Int64(vec![1, 3]),
            Column::Boolean(vec![true, false]),
            Column::Varchar(strings),
        ],
        2,
    )
    .unwrap();
    let mut metrics = Metrics::new(&schema());
    metrics.update(&b);
    assert_eq!(
        metrics.results(&schema()),
        vec![
            "num: mean = 2.000000",
            "flag: entropy = 1.000000",
            "text: ASCII characters = 5",
        ]
    );
}

#[test]
fn truncated_file() {
    let mut bytes = Vec::new();
    let mut writer = FileWriter::new(&mut bytes, schema()).unwrap();
    writer.write_batch(&batch(2)).unwrap();
    writer.finish().unwrap();
    bytes.pop();
    let mut reader = FileReader::new(Cursor::new(bytes)).unwrap();
    assert!(reader.next().unwrap().is_ok());
    assert!(reader.next().unwrap().is_err());
}
