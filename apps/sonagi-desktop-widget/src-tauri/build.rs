const APP_COMMANDS: &[&str] = &[
    "get_widget_config",
    "get_recovery_status",
    "set_dashboard_url",
    "open_local_mode",
    "retry_dashboard_url",
    "send_sonagi_reminder",
];

fn main() {
    // Pure logic tests run with `--no-default-features` (no Tauri dependency);
    // only invoke tauri-build when the desktop binary feature is enabled.
    if std::env::var_os("CARGO_FEATURE_DESKTOP").is_some() {
        let attributes = tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(APP_COMMANDS));
        tauri_build::try_build(attributes).expect("failed to run tauri build script");
    }
}
