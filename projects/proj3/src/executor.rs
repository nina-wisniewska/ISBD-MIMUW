use crate::{
    batch::{Batch, Column, DataType, StringColumn, BATCH_SIZE},
    format::{FileReader, FileWriter},
    metastore::{DbResult, Metastore},
    models::{CopyQuery, TableSchema},
    planner::Plan,
};
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::{BufReader, BufWriter},
    path::Path,
};
use uuid::Uuid;

pub fn execute(db: &mut Metastore, plan: Plan) -> DbResult<Option<Vec<Batch>>> {
    match plan {
        Plan::Copy {
            id,
            schema,
            query,
            mapping,
            width,
        } => {
            let dir = db.table_dir(&id);
            fs::create_dir_all(&dir)?;
            let name = format!("{}.db", Uuid::new_v4());
            let path = dir.join(&name);
            let result = import_csv(&path, &schema, &query, &mapping, width)
                .and_then(|_| db.add_file(&id, name));
            if result.is_err() {
                let _ = fs::remove_file(path);
            }
            result?;
            Ok(None)
        }
        Plan::Select { files, columns } => {
            let mut result = Vec::new();
            for file in files {
                for batch in FileReader::new(BufReader::new(File::open(file)?))? {
                    let batch = batch?;
                    let selected = columns
                        .iter()
                        .map(|&i| {
                            batch
                                .columns
                                .get(i)
                                .cloned()
                                .ok_or("column missing in data file")
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    result.push(Batch::new(selected, batch.row_count)?);
                }
            }
            Ok(Some(result))
        }
    }
}

fn import_csv(
    path: &Path,
    schema: &TableSchema,
    query: &CopyQuery,
    mapping: &[usize],
    width: usize,
) -> DbResult<()> {
    let physical = schema.physical_schema();
    let empty_columns = || {
        physical
            .iter()
            .map(|spec| match spec.data_type {
                DataType::Int64 => Column::Int64(Vec::new()),
                DataType::Varchar => Column::Varchar(StringColumn::new()),
                DataType::Boolean => unreachable!(),
            })
            .collect::<Vec<_>>()
    };
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(query.does_csv_contain_header)
        .from_path(&query.source_filepath)?;
    let valid_width =
        |actual| actual == width || (query.destination_columns.is_some() && actual > width);
    if query.does_csv_contain_header && !valid_width(reader.headers()?.len()) {
        return Err("CSV header has wrong number of columns".into());
    }
    let file = File::create(path)?;
    let mut writer = FileWriter::new(BufWriter::new(&file), physical.clone())?;
    let mut columns = empty_columns();
    let mut count = 0;
    for record in reader.records() {
        let record = record?;
        if !valid_width(record.len()) {
            return Err("CSV record has wrong number of columns".into());
        }
        for (column, &source) in columns.iter_mut().zip(mapping) {
            let value = &record[source];
            match column {
                Column::Int64(values) => values.push(value.parse::<i64>()?),
                Column::Varchar(values) => values.push(value),
                Column::Boolean(_) => unreachable!(),
            }
        }
        count += 1;
        if count == BATCH_SIZE {
            writer.write_batch(&Batch::new(
                std::mem::replace(&mut columns, empty_columns()),
                count,
            )?)?;
            count = 0;
        }
    }
    if count > 0 {
        writer.write_batch(&Batch::new(columns, count)?)?;
    }
    writer.finish()?;
    file.sync_all()?;
    Ok(())
}

pub fn result_json(batches: &[Batch], limit: Option<usize>) -> Value {
    let mut remaining = limit.unwrap_or(usize::MAX);
    let mut result = Vec::new();
    for batch in batches {
        let count = batch.row_count.min(remaining);
        if count == 0 {
            break;
        }
        let columns: Vec<Value> = batch
            .columns
            .iter()
            .map(|column| match column {
                Column::Int64(values) => json!(&values[..count]),
                Column::Varchar(values) => json!((0..count)
                    .map(|i| values.get(i).unwrap())
                    .collect::<Vec<_>>()),
                Column::Boolean(values) => json!(&values[..count]),
            })
            .collect();
        result.push(json!({"rowCount": count, "columns": columns}));
        remaining -= count;
    }
    json!(result)
}
