fn main() {
    let cache = "../data/signed-catalog.json";
    println!("cargo:rerun-if-changed={cache}");
    let stamp = std::fs::metadata(cache)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    println!("cargo:rustc-env=LYRITO_SNAPSHOT_TIME={stamp}");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(
        out.join("upstream.json"),
        match std::fs::read(cache) {
            Ok(bytes) if !bytes.is_empty() => bytes,
            _ if std::env::var("PROFILE").as_deref() == Ok("release") => {
                panic!("Run python -m registry.catalog before building")
            }
            _ => Vec::new(),
        },
    )
    .unwrap();
    tauri_build::build();
}
