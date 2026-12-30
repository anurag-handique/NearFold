fn main() {
    // Naming the commands makes each one refused unless capabilities/main.json allows it.
    let commands = tauri_build::AppManifest::new().commands(&[
        "add_root",
        "list_roots",
        "remove_root",
        "start_scan",
        "pause_scan",
        "resume_scan",
        "cancel_scan",
        "list_scan_jobs",
        "list_scan_errors",
        "search_files",
        "get_privacy_status",
        "reset_index",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))
        .expect("the Tauri build failed");
}
