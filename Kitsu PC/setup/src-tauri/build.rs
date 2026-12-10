use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=KITSU_INSTALLER");
    // The real Kitsu installer is packed inside this program. Without one (a dev build) an empty stand-in is used.
    let path = match env::var("KITSU_INSTALLER") {
        Ok(path) if !path.is_empty() => path,
        _ => {
            let stub = PathBuf::from(env::var("OUT_DIR").unwrap()).join("installer.stub");
            fs::write(&stub, b"").unwrap();
            stub.to_string_lossy().into_owned()
        }
    };
    println!("cargo:rerun-if-changed={path}");
    println!("cargo:rustc-env=KITSU_INSTALLER_PATH={path}");
    tauri_build::build();
}
