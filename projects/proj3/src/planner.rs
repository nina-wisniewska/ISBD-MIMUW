use crate::{
    metastore::{DbResult, Metastore},
    models::{ColumnReference, CopyQuery, TableSchema},
};
use serde_json::Value;
use std::path::PathBuf;

pub enum Plan {
    Copy {
        id: String,
        schema: TableSchema,
        query: CopyQuery,
        mapping: Vec<usize>,
        width: usize,
    },
    Select {
        files: Vec<PathBuf>,
        columns: Vec<usize>,
    },
}

pub fn plan(db: &Metastore, definition: &Value) -> DbResult<Plan> {
    if definition.get("destinationTableName").is_some()
        || definition.get("sourceFilepath").is_some()
    {
        let query: CopyQuery = serde_json::from_value(definition.clone())?;
        let (id, table) = db
            .tables
            .iter()
            .find(|(_, t)| t.schema.name == query.destination_table_name)
            .ok_or("table does not exist")?;
        let schema = table.schema.clone();
        let (mapping, width) = if let Some(names) = &query.destination_columns {
            let mut mapping = Vec::new();
            for column in &schema.columns {
                let mut positions = names
                    .iter()
                    .enumerate()
                    .filter(|(_, name)| *name == &column.name);
                let position = positions.next().ok_or("missing destination column")?.0;
                if positions.next().is_some() {
                    return Err("duplicate destination column".into());
                }
                mapping.push(position);
            }
            // An empty name skips a source column.
            if names
                .iter()
                .any(|name| !name.is_empty() && !schema.columns.iter().any(|c| &c.name == name))
            {
                return Err("unknown destination column".into());
            }
            (mapping, names.len())
        } else {
            ((0..schema.columns.len()).collect(), schema.columns.len())
        };
        return Ok(Plan::Copy {
            id: id.clone(),
            schema,
            query,
            mapping,
            width,
        });
    }
    if ["whereClause", "orderByClause", "limitClause"]
        .iter()
        .any(|key| definition.get(*key).is_some_and(|v| !v.is_null()))
    {
        return Err("extended SELECT is not supported".into());
    }
    let references: Option<Vec<ColumnReference>> = definition
        .get("columnClauses")
        .map(|v| serde_json::from_value(v.clone()))
        .transpose()?;
    let table_name = definition
        .get("tableName")
        .and_then(Value::as_str)
        .or_else(|| references.as_ref()?.first().map(|r| r.table_name.as_str()))
        .ok_or("missing table name")?;
    let (id, table) = db
        .tables
        .iter()
        .find(|(_, t)| t.schema.name == table_name)
        .ok_or("table does not exist")?;
    let columns = if let Some(references) = &references {
        if references.is_empty() {
            return Err("empty column list".into());
        }
        let mut columns = Vec::new();
        for reference in references {
            if reference.table_name != table_name {
                return Err("multiple tables are not supported".into());
            }
            columns.push(
                table
                    .schema
                    .columns
                    .iter()
                    .position(|c| c.name == reference.column_name)
                    .ok_or("unknown column")?,
            );
        }
        columns
    } else {
        (0..table.schema.columns.len()).collect()
    };
    let files = table
        .files
        .iter()
        .map(|file| db.table_dir(id).join(file))
        .collect();
    Ok(Plan::Select { files, columns })
}
