use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=KITSU_CINEMA_ADDON");
    let root_env = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join("..").join(".env");
    if root_env.exists() {
        println!("cargo:rerun-if-changed={}", root_env.display());
    }
    if env::var("KITSU_CINEMA_ADDON").ok().filter(|v| !v.trim().is_empty()).is_some() {
        return;
    }
    if let Ok(text) = fs::read_to_string(&root_env) {
        for line in text.lines() {
            let trimmed = line.trim();
            if let Some(val) = trimmed.strip_prefix("KITSU_CINEMA_ADDON=") {
                let v = val.trim().trim_matches('"').trim_matches('\'');
                if !v.is_empty() {
                    println!("cargo:rustc-env=KITSU_CINEMA_ADDON={v}");
                    return;
                }
            }
        }
    }
}
