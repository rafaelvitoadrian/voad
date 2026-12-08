use crate::db::SessionManager;
use crate::models::{CodeSnippet, ConnectRequest, SavedConnection, ToadOptions, WorkspaceLayout};
use crate::sql_engine;
use crate::store::UserStore;
use crate::tns;
use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{delete, get, post, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub store: Arc<UserStore>,
    pub sessions: Arc<SessionManager>,
}

const INDEX_HTML: &str = include_str!("../web/index.html");
const STYLES_CSS: &str = include_str!("../web/styles.css");
const APP_JS: &str = include_str!("../web/app.js");

pub fn router(state: AppState) -> Router {
    Router::new()
        // Static embedded UI assets
        .route("/", get(serve_index))
        .route("/styles.css", get(serve_css))
        .route("/app.js", get(serve_js))
        // Login & Connection Management (TfrmLogin)
        .route("/api/connections", get(list_connections).post(upsert_connection))
        .route("/api/connections/{id}", delete(delete_connection))
        .route("/api/connections/reorder", post(reorder_connections))
        .route("/api/connections/export", post(export_connections))
        .route("/api/connections/import", post(import_connections))
        .route("/api/connections/test", post(test_connections))
        // Network files (TNSNames, SQLNET, LDAP) & TNSPing
        .route("/api/network/status", get(network_status))
        .route("/api/network/tns", get(list_tns_entries))
        .route("/api/network/file/{kind}", get(get_network_file).put(put_network_file))
        .route("/api/network/tnsping", post(run_tnsping))
        // Active Sessions (Connection Bar)
        .route("/api/sessions", get(list_active_sessions))
        .route("/api/sessions/connect", post(connect_session))
        .route("/api/sessions/{sid}/disconnect", post(disconnect_session))
        .route("/api/sessions/disconnect-all", post(disconnect_all_sessions))
        .route("/api/sessions/{sid}/commit", post(commit_session))
        .route("/api/sessions/{sid}/rollback", post(rollback_session))
        .route("/api/sessions/{sid}/ping", post(ping_session))
        .route("/api/sessions/{sid}/schema", post(set_current_schema))
        .route("/api/sessions/{sid}/flags", post(update_session_flags))
        // Editor & Execution (TFormToadEditor)
        .route("/api/sessions/{sid}/execute", post(execute_statement))
        .route("/api/sessions/{sid}/execute-script", post(execute_script))
        .route("/api/sessions/{sid}/explain", post(explain_plan))
        .route("/api/sql/format", post(format_sql_api))
        .route("/api/sql/case", post(transform_case_api))
        .route("/api/sql/make-code", post(make_code_api))
        .route("/api/sql/strip-code", post(strip_code_api))
        .route("/api/sql/navigator", post(navigator_api))
        .route("/api/sql/analyze", post(analyze_code_api))
        .route("/api/sql/variables", post(extract_variables_api))
        // Schema Browser (TfrmObjects + 55 RHS forms)
        .route("/api/sessions/{sid}/schemas", get(list_schemas))
        .route("/api/sessions/{sid}/objects", get(list_objects))
        .route("/api/sessions/{sid}/objects/detail", get(get_object_detail))
        .route("/api/sessions/{sid}/objects/edit-row", post(edit_table_row))
        .route("/api/sessions/{sid}/objects/compile-invalid", post(compile_invalid))
        // Session Browser (TSessionBrowserForm)
        .route("/api/sessions/{sid}/session-browser", get(get_session_browser))
        .route("/api/sessions/{sid}/session-browser/{target_sid}", get(get_session_browser_detail))
        .route("/api/sessions/{sid}/session-browser/action", post(session_browser_action))
        // Database Browser, Tablespaces, Health Check, Compare, Search, Export DDL
        .route("/api/sessions/{sid}/database-browser", get(get_database_browser))
        .route("/api/sessions/{sid}/tablespaces", get(get_tablespaces))
        .route("/api/sessions/{sid}/health-check", post(run_health_check))
        .route("/api/health-runs", get(list_health_runs))
        .route("/api/sessions/{sid}/object-search", post(run_object_search))
        .route("/api/sessions/{sid}/compare-schemas", post(run_compare_schemas))
        .route("/api/sessions/{sid}/compare-data", post(run_compare_data))
        .route("/api/sessions/{sid}/export-ddl", post(run_export_ddl))
        // SQL Recall, Spool SQL, Snippets, Favorites, Workspaces, Scripts, Options
        .route("/api/sql-recall", get(list_sql_recall).post(save_named_sql))
        .route("/api/sql-recall/{id}", delete(delete_sql_recall))
        .route("/api/sql-recall/{id}/name", put(name_sql_recall))
        .route("/api/spool", get(list_spool).delete(clear_spool))
        .route("/api/snippets", get(list_snippets).post(upsert_snippet))
        .route("/api/snippets/{id}", delete(delete_snippet))
        .route("/api/favorites", get(list_favorites).post(add_favorite))
        .route("/api/favorites/{id}", delete(delete_favorite))
        .route("/api/workspaces", get(list_workspaces).post(save_workspace))
        .route("/api/scripts", get(list_bundled_scripts))
        .route("/api/options", get(get_options).put(save_options))
        .nest("/api/enterprise", crate::enterprise::router())
        .with_state(state)
}

async fn serve_index() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn serve_css() -> Response {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], STYLES_CSS).into_response()
}

async fn serve_js() -> Response {
    (
        [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        APP_JS,
    )
        .into_response()
}

fn err_resp(e: impl std::fmt::Display) -> (StatusCode, Json<Value>) {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() })))
}

// --- Connections ---
async fn list_connections(State(st): State<AppState>) -> impl IntoResponse {
    match st.store.list_connections() {
        Ok(list) => (StatusCode::OK, Json(json!({ "connections": list }))),
        Err(e) => err_resp(e),
    }
}

async fn upsert_connection(
    State(st): State<AppState>,
    Json(sc): Json<SavedConnection>,
) -> impl IntoResponse {
    match st.store.upsert_connection(sc) {
        Ok(saved) => (StatusCode::OK, Json(json!({ "connection": saved }))),
        Err(e) => err_resp(e),
    }
}

async fn delete_connection(State(st): State<AppState>, Path(id): Path<String>) -> impl IntoResponse {
    match st.store.delete_connection(&id) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct ReorderReq {
    ids: Vec<String>,
}
async fn reorder_connections(State(st): State<AppState>, Json(req): Json<ReorderReq>) -> impl IntoResponse {
    match st.store.reorder_connections(&req.ids) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct PassphraseReq {
    passphrase: Option<String>,
}
async fn export_connections(State(st): State<AppState>, Json(req): Json<PassphraseReq>) -> impl IntoResponse {
    match st.store.export_connections(req.passphrase.as_deref()) {
        Ok(items) => (StatusCode::OK, Json(json!({ "connections": items }))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct ImportConnReq {
    connections: Vec<SavedConnection>,
    passphrase: Option<String>,
}
async fn import_connections(State(st): State<AppState>, Json(req): Json<ImportConnReq>) -> impl IntoResponse {
    match st.store.import_connections(req.connections, req.passphrase.as_deref()) {
        Ok(count) => (StatusCode::OK, Json(json!({ "imported": count }))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct TestConnReq {
    ids: Vec<String>,
}
async fn test_connections(State(st): State<AppState>, Json(req): Json<TestConnReq>) -> impl IntoResponse {
    let mut results = Vec::new();
    for id in req.ids {
        if let Ok(Some(sc)) = st.store.get_connection(&id) {
            let ping = tns::tnsping(
                &sc.database,
                if sc.host.is_empty() { None } else { Some(&sc.host) },
                Some(sc.port),
            )
            .await;
            results.push(json!({
                "id": sc.id,
                "user": sc.user,
                "database": sc.database,
                "ok": ping.ok,
                "latency_ms": ping.latency_ms,
                "message": ping.message,
            }));
        }
    }
    (StatusCode::OK, Json(json!({ "results": results })))
}

// --- Network / TNS ---
async fn network_status() -> impl IntoResponse {
    Json(tns::get_network_files_status())
}

async fn list_tns_entries() -> impl IntoResponse {
    Json(json!({ "entries": tns::load_tns_entries() }))
}

async fn get_network_file(Path(kind): Path<String>) -> impl IntoResponse {
    match tns::read_network_file(&kind) {
        Ok((path, content)) => (StatusCode::OK, Json(json!({ "path": path, "content": content }))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct SaveNetFileReq {
    content: String,
}
async fn put_network_file(
    Path(kind): Path<String>,
    Json(req): Json<SaveNetFileReq>,
) -> impl IntoResponse {
    match tns::write_network_file(&kind, &req.content) {
        Ok(path) => (
            StatusCode::OK,
            Json(json!({ "path": path, "entries": tns::load_tns_entries() })),
        ),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct TnsPingReq {
    target: String,
    host: Option<String>,
    port: Option<u16>,
}
async fn run_tnsping(Json(req): Json<TnsPingReq>) -> impl IntoResponse {
    let res = tns::tnsping(&req.target, req.host.as_deref(), req.port).await;
    Json(res)
}

// --- Active Sessions ---
async fn list_active_sessions(State(st): State<AppState>) -> impl IntoResponse {
    Json(json!({ "sessions": st.sessions.list().await }))
}

async fn connect_session(
    State(st): State<AppState>,
    Json(req): Json<ConnectRequest>,
) -> impl IntoResponse {
    match st.sessions.connect(req).await {
        Ok(info) => (StatusCode::OK, Json(json!({ "session": info }))),
        Err(e) => err_resp(e),
    }
}

async fn disconnect_session(State(st): State<AppState>, Path(sid): Path<String>) -> impl IntoResponse {
    match st.sessions.disconnect(&sid).await {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => err_resp(e),
    }
}

async fn disconnect_all_sessions(State(st): State<AppState>) -> impl IntoResponse {
    match st.sessions.disconnect_all().await {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => err_resp(e),
    }
}

async fn commit_session(State(st): State<AppState>, Path(sid): Path<String>) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.commit().await {
        Ok(msg) => {
            s.info.write().await.uncommitted_changes = 0;
            (StatusCode::OK, Json(json!({ "message": msg })))
        }
        Err(e) => err_resp(e),
    }
}

async fn rollback_session(State(st): State<AppState>, Path(sid): Path<String>) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.rollback().await {
        Ok(msg) => {
            s.info.write().await.uncommitted_changes = 0;
            (StatusCode::OK, Json(json!({ "message": msg })))
        }
        Err(e) => err_resp(e),
    }
}

async fn ping_session(State(st): State<AppState>, Path(sid): Path<String>) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.ping().await {
        Ok(msg) => (StatusCode::OK, Json(json!({ "ok": true, "message": msg }))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct SetSchemaReq {
    schema: String,
}
async fn set_current_schema(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Json(req): Json<SetSchemaReq>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.set_current_schema(&req.schema).await {
        Ok(()) => {
            s.info.write().await.current_schema = req.schema.to_uppercase();
            (StatusCode::OK, Json(json!({ "current_schema": req.schema.to_uppercase() })))
        }
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct SessionFlagsReq {
    auto_commit: Option<bool>,
    dbms_output_enabled: Option<bool>,
    auto_trace_enabled: Option<bool>,
    spool_enabled: Option<bool>,
}
async fn update_session_flags(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Json(req): Json<SessionFlagsReq>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    let mut info = s.info.write().await;
    if let Some(v) = req.auto_commit { info.auto_commit = v; }
    if let Some(v) = req.dbms_output_enabled { info.dbms_output_enabled = v; }
    if let Some(v) = req.auto_trace_enabled { info.auto_trace_enabled = v; }
    if let Some(v) = req.spool_enabled { info.spool_enabled = v; }
    (StatusCode::OK, Json(json!({ "session": info.clone() })))
}

// --- Editor Execution ---
#[derive(Deserialize)]
struct ExecSqlReq {
    sql: String,
    #[serde(default)]
    binds: HashMap<String, String>,
    max_rows: Option<usize>,
}

fn apply_binds(sql: &str, binds: &HashMap<String, String>) -> String {
    let mut out = sql.to_string();
    for (k, v) in binds {
        out = out.replace(k, v);
    }
    out
}

async fn execute_statement(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Json(req): Json<ExecSqlReq>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    let bound_sql = apply_binds(&req.sql, &req.binds);
    let max_rows = req.max_rows.unwrap_or_else(|| st.store.get_options().map(|o| o.fetch_limit).unwrap_or(500));
    let label = {
        let i = s.info.read().await;
        format!("{}@{}", i.user, i.database)
    };
    match s.backend.execute_statement(&bound_sql, max_rows).await {
        Ok(res) => {
            if matches!(res.statement_type.as_str(), "INSERT" | "UPDATE" | "DELETE" | "MERGE") {
                let mut i = s.info.write().await;
                if !i.auto_commit {
                    i.uncommitted_changes += 1;
                }
            }
            let _ = st.store.add_sql_recall(&bound_sql, &label, res.elapsed_ms, "OK", None);
            if s.info.read().await.spool_enabled {
                let _ = st.store.add_spool(&label, &bound_sql, res.elapsed_ms, "OK", &res.message);
            }
            (StatusCode::OK, Json(json!(res)))
        }
        Err(e) => {
            let _ = st.store.add_sql_recall(&bound_sql, &label, 0, "ERROR", None);
            if s.info.read().await.spool_enabled {
                let _ = st.store.add_spool(&label, &bound_sql, 0, "ERROR", &e.to_string());
            }
            err_resp(e)
        }
    }
}

async fn execute_script(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Json(req): Json<ExecSqlReq>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    let bound_sql = apply_binds(&req.sql, &req.binds);
    let max_rows = req.max_rows.unwrap_or(500);
    let label = {
        let i = s.info.read().await;
        format!("{}@{}", i.user, i.database)
    };
    match s.backend.execute_script(&bound_sql, max_rows).await {
        Ok(res) => {
            let _ = st.store.add_sql_recall(&bound_sql, &label, res.total_elapsed_ms, if res.error_count == 0 { "OK" } else { "PARTIAL" }, None);
            if s.info.read().await.spool_enabled {
                let _ = st.store.add_spool(&label, &bound_sql, res.total_elapsed_ms, "SCRIPT", &format!("{} stmt(s), {} error(s)", res.statements.len(), res.error_count));
            }
            (StatusCode::OK, Json(json!(res)))
        }
        Err(e) => err_resp(e),
    }
}

async fn explain_plan(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Json(req): Json<ExecSqlReq>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.explain_plan(&req.sql).await {
        Ok(res) => (StatusCode::OK, Json(json!(res))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct SqlTextReq {
    sql: String,
    #[serde(default = "default_true")]
    uppercase_keywords: bool,
    #[serde(default)]
    case_only: bool,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    lang: String,
}
fn default_true() -> bool { true }

async fn format_sql_api(Json(req): Json<SqlTextReq>) -> impl IntoResponse {
    Json(json!({ "sql": sql_engine::format_sql(&req.sql, req.uppercase_keywords, req.case_only) }))
}
async fn transform_case_api(Json(req): Json<SqlTextReq>) -> impl IntoResponse {
    Json(json!({ "sql": sql_engine::transform_case(&req.sql, &req.mode) }))
}
async fn make_code_api(Json(req): Json<SqlTextReq>) -> impl IntoResponse {
    Json(json!({ "code": sql_engine::make_code(&req.sql, &req.lang) }))
}
async fn strip_code_api(Json(req): Json<SqlTextReq>) -> impl IntoResponse {
    Json(json!({ "sql": sql_engine::strip_code(&req.sql) }))
}
async fn navigator_api(Json(req): Json<SqlTextReq>) -> impl IntoResponse {
    Json(json!({ "nodes": sql_engine::build_navigator_tree(&req.sql) }))
}
async fn analyze_code_api(Json(req): Json<SqlTextReq>) -> impl IntoResponse {
    Json(sql_engine::analyze_code(&req.sql))
}
async fn extract_variables_api(Json(req): Json<SqlTextReq>) -> impl IntoResponse {
    Json(json!({ "variables": sql_engine::extract_variables(&req.sql) }))
}

// --- Schema Browser ---
#[derive(Deserialize)]
struct SchemaListQ {
    #[serde(default)]
    only_with_objects: bool,
}
async fn list_schemas(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Query(q): Query<SchemaListQ>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.list_schemas(q.only_with_objects).await {
        Ok(schemas) => (StatusCode::OK, Json(json!({ "schemas": schemas }))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct ObjListQ {
    schema: String,
    object_type: String,
    filter: Option<String>,
}
async fn list_objects(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Query(q): Query<ObjListQ>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.list_objects(&q.schema, &q.object_type, q.filter.as_deref()).await {
        Ok(objects) => (StatusCode::OK, Json(json!({ "objects": objects }))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct ObjDetailQ {
    schema: String,
    object_type: String,
    name: String,
}
async fn get_object_detail(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Query(q): Query<ObjDetailQ>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.get_object_detail(&q.schema, &q.object_type, &q.name).await {
        Ok(detail) => (StatusCode::OK, Json(json!(detail))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct EditRowReq {
    schema: String,
    table: String,
    action: String,
    pk_col: String,
    pk_val: Value,
    #[serde(default)]
    values: HashMap<String, Value>,
}
async fn edit_table_row(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Json(req): Json<EditRowReq>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.edit_table_row(&req.schema, &req.table, &req.action, &req.pk_col, &req.pk_val, &req.values).await {
        Ok(msg) => (StatusCode::OK, Json(json!({ "ok": true, "message": msg }))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct CompileInvalidReq {
    schema: String,
}
async fn compile_invalid(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Json(req): Json<CompileInvalidReq>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.compile_invalid_objects(&req.schema).await {
        Ok(res) => (StatusCode::OK, Json(res)),
        Err(e) => err_resp(e),
    }
}

// --- Session Browser ---
#[derive(Deserialize)]
struct FilterQ {
    filter: Option<String>,
}
async fn get_session_browser(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Query(q): Query<FilterQ>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.get_sessions(q.filter.as_deref()).await {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => err_resp(e),
    }
}

async fn get_session_browser_detail(
    State(st): State<AppState>,
    Path((sid, target_sid)): Path<(String, i64)>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.get_session_detail(target_sid).await {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct SessActionReq {
    sid: i64,
    serial: i64,
    action: String,
}
async fn session_browser_action(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Json(req): Json<SessActionReq>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.session_action(req.sid, req.serial, &req.action).await {
        Ok(msg) => (StatusCode::OK, Json(json!({ "ok": true, "message": msg }))),
        Err(e) => err_resp(e),
    }
}

// --- DBA & Utilities ---
async fn get_database_browser(State(st): State<AppState>, Path(sid): Path<String>) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.get_database_browser().await {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => err_resp(e),
    }
}

async fn get_tablespaces(State(st): State<AppState>, Path(sid): Path<String>) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.get_tablespaces().await {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct HealthReq {
    checked_ids: Option<Vec<String>>,
}
async fn run_health_check(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Json(req): Json<HealthReq>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.run_health_check(req.checked_ids).await {
        Ok(run) => {
            let _ = st.store.save_health_run(&run);
            (StatusCode::OK, Json(json!(run)))
        }
        Err(e) => err_resp(e),
    }
}

async fn list_health_runs(State(st): State<AppState>) -> impl IntoResponse {
    match st.store.list_health_runs(10) {
        Ok(runs) => (StatusCode::OK, Json(json!({ "runs": runs }))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct ObjectSearchReq {
    term: String,
    #[serde(default)]
    schemas: Vec<String>,
    #[serde(default = "default_true")]
    search_objects: bool,
    #[serde(default = "default_true")]
    search_columns: bool,
    #[serde(default = "default_true")]
    search_source: bool,
}
async fn run_object_search(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Json(req): Json<ObjectSearchReq>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.object_search(&req.term, &req.schemas, req.search_objects, req.search_columns, req.search_source).await {
        Ok(hits) => (StatusCode::OK, Json(json!({ "results": hits }))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct CompareSchemasReq {
    source_schema: String,
    target_schema: String,
}
async fn run_compare_schemas(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Json(req): Json<CompareSchemasReq>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.compare_schemas(&req.source_schema, &req.target_schema).await {
        Ok(res) => (StatusCode::OK, Json(json!(res))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct CompareDataReq {
    source_schema: String,
    source_table: String,
    target_schema: String,
    target_table: String,
}
async fn run_compare_data(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Json(req): Json<CompareDataReq>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.compare_data(&req.source_schema, &req.source_table, &req.target_schema, &req.target_table).await {
        Ok(res) => (StatusCode::OK, Json(json!(res))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct ExportDdlReq {
    schema: String,
    #[serde(default)]
    object_types: Vec<String>,
    #[serde(default)]
    object_names: Vec<String>,
}
async fn run_export_ddl(
    State(st): State<AppState>,
    Path(sid): Path<String>,
    Json(req): Json<ExportDdlReq>,
) -> impl IntoResponse {
    let Ok(s) = st.sessions.get(&sid).await else { return err_resp("Session not found"); };
    match s.backend.export_ddl(&req.schema, &req.object_types, &req.object_names).await {
        Ok(ddl) => (StatusCode::OK, Json(json!({ "ddl": ddl }))),
        Err(e) => err_resp(e),
    }
}

// --- SQL Recall, Spool, Snippets, Favorites, Workspaces, Scripts, Options ---
#[derive(Deserialize)]
struct RecallQ {
    #[serde(default)]
    named_only: bool,
    filter: Option<String>,
}
async fn list_sql_recall(State(st): State<AppState>, Query(q): Query<RecallQ>) -> impl IntoResponse {
    match st.store.list_sql_recall(q.named_only, q.filter.as_deref()) {
        Ok(entries) => (StatusCode::OK, Json(json!({ "entries": entries }))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct SaveNamedSqlReq {
    sql: String,
    name: String,
    #[serde(default)]
    connection_label: String,
}
async fn save_named_sql(State(st): State<AppState>, Json(req): Json<SaveNamedSqlReq>) -> impl IntoResponse {
    match st.store.add_sql_recall(&req.sql, &req.connection_label, 0, "SAVED", Some(req.name)) {
        Ok(e) => (StatusCode::OK, Json(json!({ "entry": e }))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct NameReq { name: String }
async fn name_sql_recall(State(st): State<AppState>, Path(id): Path<String>, Json(req): Json<NameReq>) -> impl IntoResponse {
    match st.store.name_sql_recall(&id, &req.name) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => err_resp(e),
    }
}

async fn delete_sql_recall(State(st): State<AppState>, Path(id): Path<String>) -> impl IntoResponse {
    match st.store.delete_sql_recall(&id) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => err_resp(e),
    }
}

async fn list_spool(State(st): State<AppState>) -> impl IntoResponse {
    match st.store.list_spool() {
        Ok(entries) => (StatusCode::OK, Json(json!({ "entries": entries }))),
        Err(e) => err_resp(e),
    }
}

async fn clear_spool(State(st): State<AppState>) -> impl IntoResponse {
    match st.store.clear_spool() {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => err_resp(e),
    }
}

async fn list_snippets(State(st): State<AppState>) -> impl IntoResponse {
    match st.store.list_snippets() {
        Ok(items) => (StatusCode::OK, Json(json!({ "snippets": items }))),
        Err(e) => err_resp(e),
    }
}

async fn upsert_snippet(State(st): State<AppState>, Json(s): Json<CodeSnippet>) -> impl IntoResponse {
    match st.store.upsert_snippet(s) {
        Ok(saved) => (StatusCode::OK, Json(json!({ "snippet": saved }))),
        Err(e) => err_resp(e),
    }
}

async fn delete_snippet(State(st): State<AppState>, Path(id): Path<String>) -> impl IntoResponse {
    match st.store.delete_snippet(&id) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => err_resp(e),
    }
}

async fn list_favorites(State(st): State<AppState>) -> impl IntoResponse {
    match st.store.list_favorites() {
        Ok(items) => (StatusCode::OK, Json(json!({ "favorites": items }))),
        Err(e) => err_resp(e),
    }
}

#[derive(Deserialize)]
struct AddFavReq {
    folder: String,
    schema: String,
    object_type: String,
    object_name: String,
}
async fn add_favorite(State(st): State<AppState>, Json(req): Json<AddFavReq>) -> impl IntoResponse {
    match st.store.add_favorite(&req.folder, &req.schema, &req.object_type, &req.object_name) {
        Ok(id) => (StatusCode::OK, Json(json!({ "id": id }))),
        Err(e) => err_resp(e),
    }
}

async fn delete_favorite(State(st): State<AppState>, Path(id): Path<String>) -> impl IntoResponse {
    match st.store.delete_favorite(&id) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => err_resp(e),
    }
}

async fn list_workspaces(State(st): State<AppState>) -> impl IntoResponse {
    match st.store.list_workspaces() {
        Ok(list) => (StatusCode::OK, Json(json!({ "workspaces": list }))),
        Err(e) => err_resp(e),
    }
}

async fn save_workspace(State(st): State<AppState>, Json(ws): Json<WorkspaceLayout>) -> impl IntoResponse {
    match st.store.save_workspace(ws) {
        Ok(saved) => (StatusCode::OK, Json(json!({ "workspace": saved }))),
        Err(e) => err_resp(e),
    }
}

async fn get_options(State(st): State<AppState>) -> impl IntoResponse {
    match st.store.get_options() {
        Ok(opts) => (StatusCode::OK, Json(json!(opts))),
        Err(e) => err_resp(e),
    }
}

async fn save_options(State(st): State<AppState>, Json(opts): Json<ToadOptions>) -> impl IntoResponse {
    match st.store.save_options(&opts) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true, "options": opts }))),
        Err(e) => err_resp(e),
    }
}

/// Bundled DBA & Schema Objects Script Manager catalog (clean-room Rust reimplementation).
async fn list_bundled_scripts() -> impl IntoResponse {
    Json(json!({
        "scripts": [
            { "category": "DBA", "name": "who.sql", "title": "Active Database Sessions", "sql": "SELECT sid, serial#, username, status, osuser, machine, program, module, event\n  FROM v$session\n WHERE username IS NOT NULL\n ORDER BY status, sid;" },
            { "category": "DBA", "name": "version.sql", "title": "Database Version Banner", "sql": "SELECT banner FROM v$version WHERE ROWNUM = 1;" },
            { "category": "DBA", "name": "tspc.sql", "title": "Tablespace Utilization Summary", "sql": "SELECT tablespace_name, status, contents, total_mb, used_mb, free_mb, pct_used\n  FROM dba_tablespace_usage_metrics\n ORDER BY pct_used DESC;" },
            { "category": "Schema Objects", "name": "hr_payroll.sql", "title": "HR Department Payroll Summary", "sql": "SELECT d.department_id, d.department_name, COUNT(e.employee_id) AS headcount,\n       ROUND(AVG(e.salary), 2) AS avg_salary, SUM(e.salary) AS total_salary\n  FROM hr.departments d\n  LEFT JOIN hr.employees e ON d.department_id = e.department_id\n GROUP BY d.department_id, d.department_name\n ORDER BY total_salary DESC;" },
            { "category": "Schema Objects", "name": "top_earners.sql", "title": "Top 10 Highest Paid Employees", "sql": "SELECT e.employee_id, e.first_name || ' ' || e.last_name AS full_name,\n       j.job_title, d.department_name, e.salary\n  FROM hr.employees e\n  JOIN hr.jobs j ON e.job_id = j.job_id\n  JOIN hr.departments d ON e.department_id = d.department_id\n ORDER BY e.salary DESC\n FETCH FIRST 10 ROWS ONLY;" },
            { "category": "Schema Objects", "name": "sales_orders.sql", "title": "Sales Orders Revenue Breakdown", "sql": "SELECT c.customer_name, c.tier, c.country, COUNT(o.order_id) AS order_count,\n       SUM(o.total_amount) AS total_revenue\n  FROM sales.customers c\n  JOIN sales.orders o ON c.customer_id = o.customer_id\n GROUP BY c.customer_name, c.tier, c.country\n ORDER BY total_revenue DESC;" },
            { "category": "PL/SQL", "name": "dbms_output_demo.sql", "title": "PL/SQL DBMS_OUTPUT Demo Block", "sql": "DECLARE\n  v_app VARCHAR2(50) := 'Voad Rust Oracle IDE';\nBEGIN\n  DBMS_OUTPUT.PUT_LINE('Hello from ' || v_app);\n  DBMS_OUTPUT.PUT_LINE('Connection verified and PL/SQL engine ready.');\nEND;\n/" }
        ]
    }))
}
