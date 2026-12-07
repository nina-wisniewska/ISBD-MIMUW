use proj3::{
    api::{router, AppState},
    metastore::{DbResult, Metastore},
};
use std::env;

#[tokio::main]
async fn main() -> DbResult<()> {
    let port = env::var("PORT").unwrap_or_else(|_| "8080".into());
    let storage = env::var("STORAGE_DIR").unwrap_or_else(|_| "storage".into());
    let author = env::var("DB_AUTHOR").unwrap_or_else(|_| env!("CARGO_PKG_AUTHORS").into());
    let state = AppState::new(Metastore::open(storage)?, author);
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}")).await?;
    println!("Listening on port {port}");
    axum::serve(listener, router(state)).await?;
    Ok(())
}
