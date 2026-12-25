fn main() {
    // Pure logic tests run with `--no-default-features` (no Tauri dependency);
    // only invoke tauri-build when the desktop binary feature is enabled.
    if std::env::var_os("CARGO_FEATURE_DESKTOP").is_some() {
        tauri_build::build();
    }
}
