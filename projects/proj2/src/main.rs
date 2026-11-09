use std::{env, error::Error, fs::File, io::BufReader};
use proj2::batch::{Batch, Column, ColumnSchema, DataType, StringColumn, BATCH_SIZE};
use proj2::format::{FileReader, FileWriter};
use proj2::metrics::Metrics;

fn generate(path: &str) -> Result<(), Box<dyn Error>> {
    let schema = vec![
        ColumnSchema { name: "number".into(), data_type: DataType::Int64 },
        ColumnSchema { name: "active".into(), data_type: DataType::Boolean },
        ColumnSchema { name: "first_name".into(), data_type: DataType::Varchar },
        ColumnSchema { name: "last_name".into(), data_type: DataType::Varchar },
    ];
    let mut first_names = StringColumn::new();
    let mut last_names = StringColumn::new();
    for (first, last) in [("Anna", "Nowak"), ("Jan", "Kowalski"), ("Zoë", "Żak"), ("", "Smith")].iter() {
        first_names.push(first);
        last_names.push(last);
    }
    let batch = Batch::new(vec![
        Column::Int64(vec![10, 20, -5, 15]),
        Column::Boolean(vec![true, false, true, true]),
        Column::Varchar(first_names),
        Column::Varchar(last_names),
    ], 4)?;
    let mut writer = FileWriter::new(File::create(path)?, schema)?;
    writer.write_batch(&batch)?;
    writer.finish()?;
    println!("Saved {path} (batch size limit: {BATCH_SIZE})");
    Ok(())
}

fn analyze(path: &str) -> Result<(), Box<dyn Error>> {
    let mut reader = FileReader::new(BufReader::new(File::open(path)?))?;
    let mut metrics = Metrics::new(&reader.schema);
    let schema = reader.schema.clone();
    for batch in &mut reader {
        metrics.update(&batch?);
    }
    for line in metrics.results(&schema) {
        println!("{line}");
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 3 {
        eprintln!("Usage: {} <generate|analyze> <file>", args[0]);
        std::process::exit(1);
    }
    match args[1].as_str() {
        "generate" => generate(&args[2]),
        "analyze" => analyze(&args[2]),
        _ => Err("unknown command".into()),
    }
}
