use crate::models::TableSchema;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub type DbResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Clone, Serialize, Deserialize)]
pub struct Table {
    pub schema: TableSchema,
    pub files: Vec<String>,
}

pub struct Metastore {
    pub root: PathBuf,
    pub tables: BTreeMap<String, Table>,
}

impl Metastore {
    pub fn open(root: impl AsRef<Path>) -> DbResult<Self> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(root.join("tables"))?;
        let tables = match fs::read(root.join("metastore.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(e) => return Err(e.into()),
        };
        Ok(Self { root, tables })
    }

    fn commit(&mut self, tables: BTreeMap<String, Table>) -> DbResult<()> {
        let temporary = self.root.join("metastore.tmp");
        let file = fs::File::create(&temporary)?;
        serde_json::to_writer_pretty(&file, &tables)?;
        file.sync_all()?;
        fs::rename(temporary, self.root.join("metastore.json"))?;
        self.tables = tables;
        Ok(())
    }

    pub fn create(&mut self, schema: TableSchema) -> DbResult<String> {
        if schema.name.trim().is_empty() || schema.columns.is_empty() {
            return Err("table name and columns must not be empty".into());
        }
        if self.tables.values().any(|t| t.schema.name == schema.name) {
            return Err("table already exists".into());
        }
        let mut names = HashSet::new();
        for column in &schema.columns {
            if column.name.trim().is_empty()
                || column.name.len() > u16::MAX as usize
                || !names.insert(&column.name)
            {
                return Err("invalid or duplicate column name".into());
            }
        }
        let id = Uuid::new_v4().to_string();
        let mut tables = self.tables.clone();
        tables.insert(
            id.clone(),
            Table {
                schema,
                files: Vec::new(),
            },
        );
        self.commit(tables)?;
        Ok(id)
    }

    pub fn delete(&mut self, id: &str) -> DbResult<()> {
        let mut tables = self.tables.clone();
        tables.remove(id).ok_or("table does not exist")?;
        self.commit(tables)?;
        match fs::remove_dir_all(self.table_dir(id)) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => eprintln!("Cannot remove table files: {e}"),
        }
        Ok(())
    }

    pub fn table_dir(&self, id: &str) -> PathBuf {
        self.root.join("tables").join(id)
    }

    pub fn add_file(&mut self, id: &str, file: String) -> DbResult<()> {
        let mut tables = self.tables.clone();
        tables
            .get_mut(id)
            .ok_or("table does not exist")?
            .files
            .push(file);
        self.commit(tables)
    }
}
