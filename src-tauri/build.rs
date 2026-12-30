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
        "list_exclusions",
        "add_exclusion",
        "remove_exclusion",
        "get_file",
        "open_file",
        "reveal_file",
        "get_settings",
        "set_setting",
        "get_privacy_status",
        "reset_index",
        "get_storage_summary",
        "find_duplicates",
        "get_duplicate_summary",
        "list_duplicate_groups",
        "list_copies",
        "get_unexpected_type",
        "rebuild_index",
        "export_settings",
        "choose_import",
        "apply_import",
        "reset_settings",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))
        .expect("the Tauri build failed");
}
