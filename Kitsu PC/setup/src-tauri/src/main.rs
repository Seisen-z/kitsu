#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Kitsu Setup: a branded installer window. The real (silent) installer is packed inside this program;
//! it is unpacked to a temporary folder and run while this window shows live progress.
use serde_json::json;
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, State};

/// Switches Kitsu's updater started this program with (empty for a normal install).
struct Launch(Vec<String>);

static INSTALLER: &[u8] = include_bytes!(env!("KITSU_INSTALLER_PATH"));

fn expected_bytes() -> u64 {
    option_env!("KITSU_INSTALLED_BYTES")
        .and_then(|v| v.parse().ok())
        .unwrap_or(75_000_000)
}
fn install_dir() -> PathBuf {
    PathBuf::from(env::var("LOCALAPPDATA").unwrap_or_default()).join("Kitsu")
}
fn staging() -> PathBuf {
    env::temp_dir().join(format!("kitsu-setup-{}", std::process::id()))
}
fn unpack(target: &Path, mut on_progress: impl FnMut(u64, u64)) -> Result<(), String> {
    if INSTALLER.is_empty() {
        return Err("This setup was built without the Kitsu installer.".into());
    }
    fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
    let mut file = fs::File::create(target).map_err(|e| e.to_string())?;
    let total = INSTALLER.len() as u64;
    let mut done = 0u64;
    for chunk in INSTALLER.chunks(1 << 20) {
        file.write_all(chunk).map_err(|e| e.to_string())?;
        done += chunk.len() as u64;
        on_progress(done, total);
        std::thread::sleep(Duration::from_millis(40));
    }
    Ok(())
}
fn folder_size(dir: &Path) -> u64 {
    let mut total = 0;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            total += if meta.is_dir() { folder_size(&entry.path()) } else { meta.len() };
        }
    }
    total
}
fn installed_exe() -> Option<PathBuf> {
    ["kitsu_pc.exe", "Kitsu.exe"]
        .iter()
        .map(|n| install_dir().join(n))
        .find(|p| p.is_file())
}
fn run(app: AppHandle, switches: Vec<String>) -> Result<(), String> {
    let dir = staging();
    let installer = dir.join("installer.exe");
    unpack(&installer, |done, total| {
        let _ = app.emit("setup-progress", json!({"phase": "prepare", "done": done, "total": total}));
    })?;
    let expected = expected_bytes();
    let before = folder_size(&install_dir());
    let began = Instant::now();
    // This window is the only interface: the real installer always runs silently. It must not reopen Kitsu
    // itself (/R): this window does that when it is done, and both would give two Kitsu windows.
    let mut args: Vec<String> = switches
        .into_iter()
        .filter(|a| !["/P", "/S", "/R"].iter().any(|s| a.eq_ignore_ascii_case(s)))
        .collect();
    args.push("/S".into());
    let mut child = Command::new(&installer)
        .args(&args)
        .spawn()
        .map_err(|e| format!("Could not start the installer: {e}"))?;
    // Progress only ever moves forward, in small steps, so no part of the bar is skipped. Real growth
    // of the install folder and an elapsed-time estimate both pull it forward; the step limit smooths them.
    let step_limit = (expected / 200).max(1);
    let (mut shown, mut last_at, mut speed) = (0u64, Instant::now(), 0f64);
    let emit = |app: &AppHandle, shown: u64, speed: f64| {
        let _ = app.emit(
            "setup-progress",
            json!({"phase": "unpack", "done": shown, "total": expected, "speed": speed}),
        );
    };
    emit(&app, 0, 0.0);
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        std::thread::sleep(Duration::from_millis(60));
        let bytes = folder_size(&install_dir()).saturating_sub(before);
        let elapsed = began.elapsed().as_secs_f64();
        let timed = (expected as f64 * 0.9 * (1.0 - (-elapsed / 6.0).exp())) as u64;
        let target = bytes.max(timed).min(expected / 100 * 97);
        let next = target.min(shown + step_limit).max(shown);
        let now = Instant::now();
        let seconds = now.duration_since(last_at).as_secs_f64().max(0.001);
        let instant = (next - shown) as f64 / seconds;
        speed = if speed == 0.0 { instant } else { speed * 0.8 + instant * 0.2 };
        shown = next;
        last_at = now;
        emit(&app, shown, speed);
    };
    if status.success() {
        // Finish the unpack bar properly before the next stage starts.
        let steps = 40u64;
        for i in 1..=steps {
            let at = shown + (expected - shown) * i / steps;
            emit(&app, at, speed);
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    let _ = fs::remove_dir_all(&dir);
    if !status.success() {
        return Err(format!("The installer stopped with code {}.", status.code().unwrap_or(-1)));
    }
    for step in 1..=40 {
        let _ = app.emit("setup-progress", json!({"phase": "check", "done": step, "total": 40}));
        std::thread::sleep(Duration::from_millis(25));
    }
    if installed_exe().is_none() {
        return Err("Kitsu was installed, but its program file could not be found.".into());
    }
    let _ = app.emit("setup-progress", json!({"phase": "done"}));
    Ok(())
}
#[tauri::command]
async fn install(app: AppHandle, launch: State<'_, Launch>) -> Result<(), String> {
    let switches = launch.0.clone();
    tauri::async_runtime::spawn_blocking(move || run(app, switches))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
fn is_update(launch: State<'_, Launch>) -> bool {
    !launch.0.is_empty()
}
#[tauri::command]
fn launch(app: AppHandle) -> Result<(), String> {
    let exe = installed_exe().ok_or("Kitsu is not installed yet")?;
    Command::new(exe).spawn().map_err(|e| e.to_string())?;
    app.exit(0);
    Ok(())
}
#[tauri::command]
fn close(app: AppHandle) {
    app.exit(0);
}
fn main() {
    // Kitsu's updater starts this file with installer switches (/P, /R, ...). The window still opens,
    // starts by itself and reopens Kitsu when done.
    let args: Vec<String> = env::args().skip(1).collect();
    tauri::Builder::default()
        .manage(Launch(args))
        .invoke_handler(tauri::generate_handler![install, launch, close, is_update])
        .run(tauri::generate_context!())
        .expect("Kitsu Setup could not start");
}
