use proj3::{
    executor::{execute, result_json},
    metastore::Metastore,
    models::TableSchema,
    planner::plan,
};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};
use uuid::Uuid;

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("proj3-{}", Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn schema() -> TableSchema {
    serde_json::from_value(json!({"name": "people", "columns": [
        {"name": "id", "type": "INT64"},
        {"name": "name", "type": "VARCHAR"}
    ]}))
    .unwrap()
}

fn select(db: &mut Metastore, limit: Option<usize>) -> Value {
    let query = plan(db, &json!({"tableName": "people"})).unwrap();
    let batches = execute(db, query).unwrap().unwrap();
    result_json(&batches, limit)
}

#[test]
fn copy_with_mapping_and_restart() {
    let dir = TestDir::new();
    let root = dir.0.join("storage");
    let source = dir.0.join("people.csv");
    let mut text = String::from("name,ignored,id\n");
    for i in 0..1025 {
        text.push_str(&format!("\"Name, {i}\",unused,{i}\n"));
    }
    fs::write(&source, text).unwrap();
    let mut db = Metastore::open(&root).unwrap();
    let id = db.create(schema()).unwrap();
    let query = plan(
        &db,
        &json!({
            "destinationTableName": "people",
            "sourceFilepath": source,
            "doesCsvContainHeader": true,
            "destinationColumns": ["name", "", "id"]
        }),
    )
    .unwrap();
    execute(&mut db, query).unwrap();
    drop(db);

    let mut db = Metastore::open(&root).unwrap();
    assert!(db.tables.contains_key(&id));
    let result = select(&mut db, None);
    assert_eq!(result[0]["rowCount"], json!(1024));
    assert_eq!(result[1]["rowCount"], json!(1));
    assert_eq!(result[1]["columns"], json!([[1024], ["Name, 1024"]]));
    assert_eq!(
        select(&mut db, Some(2)),
        json!([
            {"rowCount": 2, "columns": [[0, 1], ["Name, 0", "Name, 1"]]}
        ])
    );
}

#[test]
fn failed_copy_leaves_previous_data() {
    let dir = TestDir::new();
    let mut db = Metastore::open(dir.0.join("storage")).unwrap();
    let id = db.create(schema()).unwrap();
    let source = dir.0.join("people.csv");
    fs::write(&source, "1,Anna\n").unwrap();
    let definition = json!({"destinationTableName": "people", "sourceFilepath": source});
    let query = plan(&db, &definition).unwrap();
    execute(&mut db, query).unwrap();

    let text = "2,Jan\n".repeat(1024) + "not_a_number,Adam\n";
    fs::write(&source, text).unwrap();
    let query = plan(&db, &definition).unwrap();
    assert!(execute(&mut db, query).is_err());
    assert_eq!(db.tables[&id].files.len(), 1);
    assert_eq!(fs::read_dir(db.table_dir(&id)).unwrap().count(), 1);
    assert_eq!(
        select(&mut db, None),
        json!([
            {"rowCount": 1, "columns": [[1], ["Anna"]]}
        ])
    );
}

#[test]
fn table_creation_and_deletion() {
    let dir = TestDir::new();
    let mut db = Metastore::open(&dir.0).unwrap();
    let id = db.create(schema()).unwrap();
    assert!(db.create(schema()).is_err());
    let mut invalid = schema();
    invalid.name = "invalid".into();
    invalid.columns.push(invalid.columns[0].clone());
    assert!(db.create(invalid).is_err());
    db.delete(&id).unwrap();
    drop(db);
    let mut db = Metastore::open(&dir.0).unwrap();
    assert!(db.tables.is_empty());
    assert_ne!(db.create(schema()).unwrap(), id);
}
