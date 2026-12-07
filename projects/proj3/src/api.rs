use crate::{
    batch::Batch,
    executor,
    metastore::Metastore,
    models::{ColumnReference, CopyQuery, QueryStatus, ResultOptions, TableSchema},
    planner,
};
use axum::{
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::Mutex as AsyncMutex;
use uuid::Uuid;

struct Query {
    definition: Value,
    status: QueryStatus,
    result: Option<Arc<Vec<Batch>>>,
    error: Option<String>,
}

#[derive(Clone)]
pub struct AppState {
    db: Arc<AsyncMutex<Metastore>>,
    queries: Arc<Mutex<BTreeMap<String, Query>>>,
    start: Instant,
    author: String,
}

impl AppState {
    pub fn new(db: Metastore, author: String) -> Self {
        Self {
            db: Arc::new(AsyncMutex::new(db)),
            queries: Arc::new(Mutex::new(BTreeMap::new())),
            start: Instant::now(),
            author,
        }
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/tables", get(tables))
        .route("/table", put(create_table))
        .route("/table/{id}", get(table).delete(delete_table))
        .route("/queries", get(queries))
        .route("/query", post(submit))
        .route("/query/{id}", get(query))
        .route("/result/{id}", get(result))
        .route("/error/{id}", get(query_error))
        .route("/system/info", get(info))
        .with_state(state)
}

fn error(status: StatusCode, message: impl ToString) -> Response {
    (status, Json(json!({"message": message.to_string()}))).into_response()
}

fn problems(message: impl ToString) -> Value {
    json!({"problems": [{"error": message.to_string()}]})
}

fn bad_request(message: impl ToString) -> Response {
    (StatusCode::BAD_REQUEST, Json(problems(message))).into_response()
}

async fn tables(State(state): State<AppState>) -> Json<Value> {
    let db = state.db.lock().await;
    Json(json!(db
        .tables
        .iter()
        .map(|(id, t)| json!({"tableId": id, "name": t.schema.name}))
        .collect::<Vec<_>>()))
}

async fn table(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let db = state.db.lock().await;
    match db.tables.get(&id) {
        Some(t) => Json(&t.schema).into_response(),
        None => error(StatusCode::NOT_FOUND, "table does not exist"),
    }
}

async fn create_table(State(state): State<AppState>, body: Bytes) -> Response {
    let schema: TableSchema = match serde_json::from_slice(&body) {
        Ok(schema) => schema,
        Err(e) => return bad_request(e),
    };
    let mut db = state.db.lock().await;
    match db.create(schema) {
        Ok(id) => Json(id).into_response(),
        Err(e) => bad_request(e),
    }
}

async fn delete_table(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let mut db = state.db.lock().await;
    if !db.tables.contains_key(&id) {
        return error(StatusCode::NOT_FOUND, "table does not exist");
    }
    match db.delete(&id) {
        Ok(()) => StatusCode::OK.into_response(),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

async fn submit(State(state): State<AppState>, body: Bytes) -> Response {
    let request: Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(e) => return bad_request(e),
    };
    let definition = match request.get("queryDefinition") {
        Some(v) if v.is_object() => v.clone(),
        _ => return bad_request("missing queryDefinition"),
    };
    if definition.get("sourceFilepath").is_some()
        || definition.get("destinationTableName").is_some()
    {
        if let Err(e) = serde_json::from_value::<CopyQuery>(definition.clone()) {
            return bad_request(e);
        }
    } else if let Some(columns) = definition.get("columnClauses") {
        if let Err(e) = serde_json::from_value::<Vec<ColumnReference>>(columns.clone()) {
            return bad_request(e);
        }
    } else if definition
        .get("tableName")
        .and_then(Value::as_str)
        .is_none()
    {
        return bad_request("missing table name");
    }
    let id = Uuid::new_v4().to_string();
    state.queries.lock().unwrap().insert(
        id.clone(),
        Query {
            definition: definition.clone(),
            status: QueryStatus::Created,
            result: None,
            error: None,
        },
    );
    let task_id = id.clone();
    tokio::spawn(async move {
        let db = state.db.clone().lock_owned().await;
        let queries = state.queries.clone();
        let worker_id = task_id.clone();
        let worker = tokio::task::spawn_blocking(move || {
            let mut db = db;
            queries.lock().unwrap().get_mut(&worker_id).unwrap().status = QueryStatus::Planning;
            let outcome = planner::plan(&db, &definition).and_then(|plan| {
                queries.lock().unwrap().get_mut(&worker_id).unwrap().status = QueryStatus::Running;
                executor::execute(&mut db, plan)
            });
            let mut registry = queries.lock().unwrap();
            let query = registry.get_mut(&worker_id).unwrap();
            match outcome {
                Ok(result) => {
                    query.result = result.map(Arc::new);
                    query.status = QueryStatus::Completed;
                }
                Err(e) => {
                    query.error = Some(e.to_string());
                    query.status = QueryStatus::Failed;
                }
            }
        })
        .await;
        if let Err(e) = worker {
            let mut registry = state.queries.lock().unwrap();
            let query = registry.get_mut(&task_id).unwrap();
            query.error = Some(e.to_string());
            query.status = QueryStatus::Failed;
        }
    });
    Json(id).into_response()
}

async fn queries(State(state): State<AppState>) -> Json<Value> {
    let queries = state.queries.lock().unwrap();
    Json(json!(queries
        .iter()
        .map(|(id, q)| json!({"queryId": id, "status": q.status}))
        .collect::<Vec<_>>()))
}

async fn query(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let queries = state.queries.lock().unwrap();
    match queries.get(&id) {
        Some(q) => Json(json!({"queryId": id, "status": q.status, "queryDefinition": q.definition, "isResultAvailable": q.result.is_some()})).into_response(),
        None => error(StatusCode::NOT_FOUND, "query does not exist"),
    }
}

async fn result(State(state): State<AppState>, Path(id): Path<String>, body: Bytes) -> Response {
    let options: ResultOptions = if body.is_empty() {
        ResultOptions::default()
    } else {
        match serde_json::from_slice(&body) {
            Ok(options) => options,
            Err(e) => return error(StatusCode::BAD_REQUEST, e),
        }
    };
    let batches = {
        let mut queries = state.queries.lock().unwrap();
        let Some(q) = queries.get_mut(&id) else {
            return error(StatusCode::NOT_FOUND, "query does not exist");
        };
        let Some(batches) = q.result.clone() else {
            return error(StatusCode::BAD_REQUEST, "result is not available");
        };
        if options.flush_result {
            q.result = None;
        }
        batches
    };
    Json(executor::result_json(&batches, options.row_limit)).into_response()
}

async fn query_error(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let queries = state.queries.lock().unwrap();
    match queries.get(&id) {
        Some(q) => match &q.error {
            Some(message) => Json(problems(message)).into_response(),
            None => error(StatusCode::BAD_REQUEST, "error is not available"),
        },
        None => error(StatusCode::NOT_FOUND, "query does not exist"),
    }
}

async fn info(State(state): State<AppState>) -> Json<Value> {
    Json(
        json!({"version": env!("CARGO_PKG_VERSION"), "interfaceVersion": "1.0.1", "author": state.author, "uptime": state.start.elapsed().as_secs()}),
    )
}
