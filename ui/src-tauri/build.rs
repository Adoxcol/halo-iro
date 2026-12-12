use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    let target = env::var("TARGET").unwrap();
    if target.contains("windows") {
        let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../..");
        let profile = env::var("PROFILE").unwrap();
        let output = root.join("target");
        let mut cmd = Command::new(env::var_os("CARGO").unwrap());
        cmd.current_dir(&root)
            .args(["build", "--locked", "-p", "halo-iro-daemon", "--target-dir"])
            .arg(&output);
        if profile == "release" {
            cmd.arg("--release");
        }
        assert!(
            cmd.status().expect("build lighting daemon").success(),
            "daemon build failed"
        );
        fs::create_dir_all("binaries").unwrap();
        fs::copy(
            output.join(&profile).join("halo-iro-daemon.exe"),
            format!("binaries/halo-iro-daemon-{target}.exe"),
        )
        .expect("stage daemon for Tauri");
        for path in ["../../crates", "../../Cargo.toml", "../../Cargo.lock"] {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    println!("cargo:rerun-if-changed=halo-iro.manifest");
    let attrs = tauri_build::Attributes::new().windows_attributes(
        tauri_build::WindowsAttributes::new().app_manifest(include_str!("halo-iro.manifest")),
    );
    tauri_build::try_build(attrs).expect("run tauri-build");
}
