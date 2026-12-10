//! The whole bridge: start the app, then run commands. The UI sends a command name and JSON,
//! and gets JSON back. No logic lives here; it is all in `kitsu_core::App`.

use kitsu_core::App;
use tokio::sync::OnceCell;

static APP: OnceCell<App> = OnceCell::const_new();

#[flutter_rust_bridge::frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_default_user_utils();
}

/// Opens the database and the video engine under `data_dir`. Safe to call more than once.
pub async fn start(data_dir: String) -> Result<(), String> {
    APP.get_or_try_init(|| async { App::start(std::path::Path::new(&data_dir)).await }).await.map(|_| ()).map_err(failure)
}

/// Runs one command and returns its JSON reply. Errors are JSON: `{"kind": "...", "message": "..."}`.
pub async fn call(command: String, args: String) -> Result<String, String> {
    let app = APP.get().ok_or_else(|| r#"{"kind":"Invalid","message":"The app has not started"}"#.to_string())?;
    let args = serde_json::from_str(&args).map_err(|e| failure(kitsu_core::CoreError::new(kitsu_core::ErrorKind::Invalid, e.to_string())))?;
    let reply = app.call(&command, args).await.map_err(failure)?;
    Ok(reply.to_string())
}

fn failure(e: kitsu_core::CoreError) -> String {
    serde_json::to_string(&e).unwrap_or_else(|_| e.message)
}
