use crate::batch::{Batch, Column, ColumnSchema, DataType};

pub enum ColumnStats {
    Int64 { sum: i128, count: u64 },
    Boolean { trues: u64, count: u64 },
    Varchar { ascii: u64 },
}

pub struct Metrics {
    stats: Vec<ColumnStats>,
}

impl Metrics {
    pub fn new(schema: &[ColumnSchema]) -> Self {
        let stats = schema
            .iter()
            .map(|column| match column.data_type {
                DataType::Int64 => ColumnStats::Int64 { sum: 0, count: 0 },
                DataType::Boolean => ColumnStats::Boolean { trues: 0, count: 0 },
                DataType::Varchar => ColumnStats::Varchar { ascii: 0 },
            })
            .collect();
        Self { stats }
    }

    pub fn update(&mut self, batch: &Batch) {
        for (stats, column) in self.stats.iter_mut().zip(&batch.columns) {
            match (stats, column) {
                (ColumnStats::Int64 { sum, count }, Column::Int64(values)) => {
                    *sum += values.iter().map(|v| *v as i128).sum::<i128>();
                    *count += values.len() as u64;
                }
                (ColumnStats::Boolean { trues, count }, Column::Boolean(values)) => {
                    *trues += values.iter().filter(|v| **v).count() as u64;
                    *count += values.len() as u64;
                }
                (ColumnStats::Varchar { ascii }, Column::Varchar(values)) => {
                    for row in 0..values.len() {
                        *ascii += values
                            .get(row)
                            .unwrap()
                            .bytes()
                            .filter(|byte| byte.is_ascii())
                            .count() as u64;
                    }
                }
                _ => unreachable!("batch was checked against schema"),
            }
        }
    }

    pub fn results(&self, schema: &[ColumnSchema]) -> Vec<String> {
        self.stats
            .iter()
            .zip(schema)
            .map(|(stats, column)| {
                let value = match stats {
                    ColumnStats::Int64 { sum, count } if *count > 0 => {
                        format!("mean = {:.6}", *sum as f64 / *count as f64)
                    }
                    ColumnStats::Int64 { .. } => "mean = n/a".to_string(),
                    ColumnStats::Boolean { trues, count } if *count > 0 => {
                        let p = *trues as f64 / *count as f64;
                        let entropy = if p == 0.0 || p == 1.0 {
                            0.0
                        } else {
                            -p * p.log2() - (1.0 - p) * (1.0 - p).log2()
                        };
                        format!("entropy = {:.6}", entropy)
                    }
                    ColumnStats::Boolean { .. } => "entropy = n/a".to_string(),
                    ColumnStats::Varchar { ascii } => format!("ASCII characters = {ascii}"),
                };
                format!("{}: {}", column.name, value)
            })
            .collect()
    }
}
