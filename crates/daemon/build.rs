fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=daemon.rc");
        println!("cargo:rerun-if-changed=daemon.manifest");
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            embed_resource::compile("daemon.rc", embed_resource::NONE)
                .manifest_required()
                .expect("embed halo-iro-daemon Windows resources");
        }
    }
}
