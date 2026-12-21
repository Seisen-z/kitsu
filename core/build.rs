use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let root_env = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join("..").join(".env");
    if root_env.exists() {
        println!("cargo:rerun-if-changed={}", root_env.display());
    }
    forward_env("KITSU_CINEMA_ADDON", &root_env);
}

fn forward_env(key: &str, root_env: &PathBuf) {
    println!("cargo:rerun-if-env-changed={key}");
    if env::var(key).ok().filter(|v| !v.trim().is_empty()).is_some() {
        return;
    }
    let prefix = format!("{key}=");
    if let Ok(text) = fs::read_to_string(root_env) {
        for line in text.lines() {
            let trimmed = line.trim();
            if let Some(val) = trimmed.strip_prefix(&prefix) {
                let v = val.trim().trim_matches('"').trim_matches('\'');
                if !v.is_empty() {
                    println!("cargo:rustc-env={key}={v}");
                    return;
                }
            }
        }
    }
}
