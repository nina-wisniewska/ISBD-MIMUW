use crate::batch::{ColumnSchema, DataType};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum LogicalType {
    Int64,
    Varchar,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: LogicalType,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TableSchema {
    pub name: String,
    pub columns: Vec<Column>,
}

impl TableSchema {
    pub fn physical_schema(&self) -> Vec<ColumnSchema> {
        self.columns
            .iter()
            .map(|column| ColumnSchema {
                name: column.name.clone(),
                data_type: match column.kind {
                    LogicalType::Int64 => DataType::Int64,
                    LogicalType::Varchar => DataType::Varchar,
                },
            })
            .collect()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyQuery {
    pub source_filepath: String,
    pub destination_table_name: String,
    #[serde(default)]
    pub does_csv_contain_header: bool,
    pub destination_columns: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnReference {
    pub table_name: String,
    pub column_name: String,
}

#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum QueryStatus {
    Created,
    Planning,
    Running,
    Completed,
    Failed,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultOptions {
    pub row_limit: Option<usize>,
    #[serde(default)]
    pub flush_result: bool,
}
