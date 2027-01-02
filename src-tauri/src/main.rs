// No console window behind the app in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod commands;
mod documents;
mod hardware;
mod hello;
mod profile;
mod share;
mod system;
mod talks;
mod vault;
mod voice;
#[cfg(windows)]
mod web;
mod window;

use neofile_core::{Engine, Parts, SystemFolders};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{Manager, RunEvent, Url, WebviewWindowBuilder};

fn main() {
    let builder = tauri::Builder::default();
    // Neofile may be by the clock without a window. Starting it again then shows that one.
    #[cfg(windows)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            system::bring_up_main(app);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build());
    builder
        // Used from Rust only: the window has no permission to call it.
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(unless_locked(Box::new(tauri::generate_handler![
            commands::add_roots,
            commands::list_roots,
            commands::remove_root,
            commands::start_scan,
            commands::pause_scan,
            commands::resume_scan,
            commands::cancel_scan,
            commands::list_scan_jobs,
            commands::list_scan_errors,
            commands::search_files,
            commands::list_exclusions,
            commands::add_exclusion,
            commands::remove_exclusion,
            commands::get_file,
            commands::open_file,
            commands::reveal_file,
            commands::can_share,
            commands::share_text,
            commands::list_similar,
            commands::compare_files,
            commands::list_empty_folders,
            commands::reveal_folder,
            commands::get_settings,
            commands::set_setting,
            commands::get_talks,
            commands::save_talks,
            commands::get_small_picture,
            commands::list_settings_backups,
            commands::back_up_settings,
            commands::read_settings_backup,
            commands::get_settings_text,
            commands::read_settings_text,
            commands::get_privacy_status,
            commands::reset_index,
            commands::get_storage_summary,
            commands::get_file_dates,
            commands::find_duplicates,
            commands::get_duplicate_summary,
            commands::list_duplicate_groups,
            commands::list_copies,
            commands::get_unexpected_type,
            commands::rebuild_index,
            commands::export_settings,
            commands::choose_import,
            commands::apply_import,
            commands::reset_settings,
            commands::search_contents,
            commands::get_text_summary,
            commands::read_text,
            commands::read_documents,
            commands::list_archive,
            commands::count_files,
            commands::close_names,
            commands::list_saved_searches,
            commands::save_search,
            commands::rename_saved_search,
            commands::delete_saved_search,
            commands::list_groups,
            commands::list_group_files,
            commands::add_group,
            commands::rename_group,
            commands::delete_group,
            commands::set_file_groups,
            commands::take_out_of_group,
            commands::set_bookmark,
            commands::list_loose_folders,
            commands::plan_moves,
            commands::approve_moves,
            commands::undo_change,
            commands::list_changes,
            commands::list_change_items,
            commands::get_hardware,
            commands::get_ai_status,
            commands::choose_model,
            commands::add_model,
            commands::download_model,
            commands::discard_download,
            commands::cancel_adding_model,
            commands::remove_model,
            commands::get_meaning_summary,
            commands::prepare_meaning,
            commands::search_meaning,
            commands::ask_question,
            commands::get_question,
            commands::drop_question,
            commands::start_ai_work,
            commands::get_ai_work,
            commands::drop_ai_work,
            commands::rename_suggested_folder,
            commands::plan_rename,
            commands::get_space_map,
            commands::get_storage_history,
            commands::delete_storage_history,
            commands::list_suggestions,
            commands::list_suggestion_items,
            commands::export_data,
            commands::cancel_export,
            commands::export_report,
            commands::automatic::get_automatic_status,
            commands::automatic::set_watched,
            commands::automatic::pause_automatic,
            commands::automatic::resume_automatic,
            commands::automatic::get_recent_files,
            commands::automatic::forget_opened_files,
            commands::automatic::list_private_folders,
            commands::automatic::add_private_folder,
            commands::automatic::remove_private_folder,
            commands::documents::list_tables,
            commands::documents::export_table,
            commands::documents::plan_extract,
            commands::documents::approve_extract,
            commands::documents::cancel_extract,
            commands::documents::get_extract_progress,
            commands::documents::reveal_extracted,
            commands::documents::list_versions,
            commands::documents::set_versions_apart,
            commands::documents::code_map,
            commands::documents::code_configs,
            commands::documents::search_code,
            commands::documents::knowledge_entities,
            commands::documents::knowledge_graph,
            commands::documents::knowledge_entity,
            commands::documents::knowledge_timeline,
            commands::documents::knowledge_deadlines,
            commands::documents::correct_date,
            commands::documents::set_reminder,
            commands::documents::check_documents,
            commands::documents::get_file_facts,
            commands::automatic::find_former_places,
            commands::automatic::list_rules,
            commands::automatic::list_rule_folders,
            commands::automatic::save_rule,
            commands::automatic::delete_rule,
            commands::automatic::preview_rule,
            commands::automatic::cancel_rule_preview,
            commands::automatic::turn_rule_on,
            commands::automatic::turn_rule_off,
            commands::automatic::get_rule_suggestions,
            commands::automatic::dismiss_rule_files,
            commands::vault::get_lock,
            commands::vault::unlock_app,
            commands::vault::lock_app,
            commands::vault::set_app_password,
            commands::vault::remove_app_password,
            commands::vault::get_hello,
            commands::vault::set_hello,
            commands::vault::unlock_with_hello,
            commands::profile::get_profile,
            commands::profile::save_profile,
            commands::profile::finish_setup,
            commands::profile::choose_picture,
            commands::vault::still_here,
            commands::vault::get_vault,
            commands::vault::create_vault,
            commands::vault::choose_vault,
            commands::vault::forget_vault,
            commands::vault::confirm_recovery,
            commands::vault::unlock_vault,
            commands::vault::lock_vault,
            commands::vault::set_vault_idle,
            commands::vault::change_vault_password,
            commands::vault::new_recovery_key,
            commands::vault::add_to_vault,
            commands::vault::cancel_vault_work,
            commands::vault::remove_original,
            commands::vault::read_vault_text,
            commands::vault::save_vault_copy,
            commands::vault::remove_from_vault,
            commands::voice::get_voice,
            commands::voice::get_devices,
            commands::voice::start_listening,
            commands::voice::voice_level,
            commands::voice::hear_so_far,
            commands::voice::finish_listening,
            commands::voice::stop_voice,
            commands::voice::read_aloud,
            commands::voice::download_voice_model,
            commands::voice::cancel_voice_download,
            commands::voice::remove_voice_model,
            commands::voice::transcribe_file,
            commands::voice::get_transcribing,
            commands::voice::cancel_transcript,
            commands::about::get_about,
            commands::about::read_licences,
            commands::about::check_for_update,
            commands::about::open_releases,
        ])))
        .setup(|app| {
            // The local folder, not the roaming one: Windows may copy roaming data to other PCs.
            let data = match trial_folder("index") {
                Some(data) => data,
                None => data_folder(app.path().app_local_data_dir()?),
            };
            let handle = app.handle().clone();
            let ai = Arc::new(ai::Ai::beside(
                std::env::current_exe().ok().as_deref(),
                app.path().resource_dir().ok().as_deref(),
                &data,
            ));
            app.manage(commands::App(Engine::open_with(
                &data,
                SystemFolders::of_this_computer(),
                Parts {
                    notify: Some(Arc::new(move |notice| window::notify(&handle, notice))),
                    reader: std::env::current_exe().ok().and_then(|program| {
                        let resources = app.path().resource_dir().ok();
                        documents::Worker::beside(
                            &program,
                            resources.as_deref(),
                            data.join("scanned-pages"),
                        )
                    }),
                    meaning: ai.meaning(),
                    look: Some(Arc::new(neofile_core::surroundings)),
                    only: trial_folder(MADE_UP_FILES),
                    idle: Some(Arc::new(neofile_core::idle_seconds)),
                    ..Parts::default()
                },
            )));
            app.manage(ai);
            app.manage(Arc::new(voice::Voice::beside(
                std::env::current_exe().ok().as_deref(),
                app.path().resource_dir().ok().as_deref(),
                &data,
            )));
            let vaults = vault::Vaults::new(&data);
            vaults.watch();
            app.manage(vaults);
            app.manage(profile::Profiles::new(&data));
            app.manage(talks::Talks::new(&data));

            let place = window::saved_place(app.handle());
            let mut config = app.config().app.windows[0].clone();
            // On Windows the interface draws the title bar.
            config.decorations = !cfg!(windows);
            if let Some(place) = place {
                let scale = window::scale_at(app.handle(), place);
                config = window::at_place(&config, place, scale);
            }
            let window = WebviewWindowBuilder::from_config(app.handle(), &config)?;
            #[cfg(windows)]
            let window = match web::environment(&data) {
                Ok(environment) => window.with_environment(environment),
                Err(_) => {
                    web::explain_missing();
                    std::process::exit(1);
                }
            };
            let window = window
                .title(if cfg!(feature = "organise-trial") {
                    "Neofile, organiser test"
                } else {
                    neofile_core::PRODUCT_NAME
                })
                .on_navigation(|url| is_app_page(url, tauri::is_dev()))
                // Hidden until it is in place, so that it does not jump.
                .visible(false)
                .build()?;
            // Without these switches the window still works, and the page holds the same keys back.
            #[cfg(windows)]
            let _ = window.with_webview(|view| web::settle(&view.controller()));
            if let Some(place) = place {
                window::restore(&window, place);
            }
            window::remember(&window, app.handle(), place);
            commands::back_up_by_itself(app.handle());
            let settings = app
                .state::<commands::App>()
                .engine()
                .and_then(|engine| engine.with(|index| index.get_settings()));
            if let Ok(settings) = settings {
                commands::follow(app.handle(), &settings);
            }
            if system::is_quiet_start() {
                // By the clock, or else waiting in the task bar.
                if system::stays(app.handle()) {
                    return Ok(());
                }
                window.minimize()?;
            }
            window.show()?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Neofile could not start")
        .run(|app, event| {
            // The process ends without dropping anything, so the queue is told here.
            if let RunEvent::Exit = event
                && let Some(app) = app.try_state::<commands::App>()
                && let Ok(engine) = app.engine()
            {
                engine.close();
            }
        });
}

type Handler = Box<dyn Fn(tauri::ipc::Invoke) -> bool + Send + Sync>;

/// While Neofile is locked, the window gets nothing from any command but the three that belong to the lock.
fn unless_locked(handler: Handler) -> Handler {
    Box::new(move |invoke| {
        let vaults = invoke
            .message
            .webview_ref()
            .try_state::<Arc<vault::Vaults>>();
        let locked = vaults.is_some_and(|vaults| vaults.is_locked());
        if locked && !commands::vault::WHILE_LOCKED.contains(&invoke.message.command()) {
            invoke.resolver.reject(vault::app_locked());
            return true;
        }
        handler(invoke)
    })
}

/// Until 2 January 2027 the app was called Nearfold, and its folder too. What is in it comes along once. If another
/// program holds it, such as that older version, it is used where it is and moved at a later start.
fn data_folder(usual: PathBuf) -> PathBuf {
    let name = usual.file_name().unwrap_or_default().to_string_lossy();
    let former = usual.with_file_name(name.replace(".neofile", ".nearfold"));
    if usual.exists() || !former.join("index.db").is_file() {
        return usual;
    }
    match fs::rename(&former, &usual) {
        Ok(()) => usual,
        Err(_) => former,
    }
}

const MADE_UP_FILES: &str = "Made-up files";

/// A folder beside the program, in the version for reviewing the organiser. It shares nothing with the usual app.
fn trial_folder(name: &str) -> Option<PathBuf> {
    if !cfg!(feature = "organise-trial") {
        return None;
    }
    let program = std::env::current_exe().expect("a program knows where it is");
    Some(program.with_file_name(name))
}

/// The window may only show the app's own bundled pages, or the local dev server while developing.
fn is_app_page(url: &Url, dev: bool) -> bool {
    match (url.scheme(), url.host_str()) {
        ("tauri", Some("localhost")) => true,
        ("http", Some("tauri.localhost")) => url.port().is_none(),
        ("http", Some("localhost")) => dev && url.port() == Some(5173),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_app_kept_under_its_former_name_comes_along() {
        let local = tempfile::tempdir().unwrap();
        let [former, usual] =
            ["io.test.nearfold", "io.test.neofile"].map(|name| local.path().join(name));
        assert_eq!(data_folder(usual.clone()), usual);
        fs::create_dir(&former).unwrap();
        fs::write(former.join("index.db"), "kept").unwrap();
        assert_eq!(data_folder(usual.clone()), usual);
        assert_eq!(fs::read_to_string(usual.join("index.db")).unwrap(), "kept");
        assert!(!former.exists());
        // An older version that is opened again makes its folder anew. It never takes the place of the newer one.
        fs::create_dir(&former).unwrap();
        fs::write(former.join("index.db"), "other").unwrap();
        assert_eq!(data_folder(usual.clone()), usual);
        assert_eq!(fs::read_to_string(usual.join("index.db")).unwrap(), "kept");
    }
    use serde_json::Value;

    fn config() -> Value {
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap()
    }

    fn allowed(url: &str, dev: bool) -> bool {
        is_app_page(&Url::parse(url).unwrap(), dev)
    }

    #[test]
    fn product_name_matches_the_config() {
        assert_eq!(config()["productName"], neofile_core::PRODUCT_NAME);
    }

    #[test]
    fn the_interface_may_call_only_our_own_commands() {
        let capability: Value =
            serde_json::from_str(include_str!("../capabilities/main.json")).unwrap();
        let build = include_str!("../build.rs");
        let permissions = capability["permissions"].as_array().unwrap();
        // What the title bar needs, which the interface draws. None of these reaches a file.
        let (window, own): (Vec<_>, Vec<_>) = permissions
            .iter()
            .map(|permission| permission.as_str().unwrap())
            .partition(|permission| permission.starts_with("core:window:"));
        let title_bar = [
            "minimize",
            "toggle-maximize",
            "close",
            "is-maximized",
            "start-dragging",
            "internal-toggle-maximize",
        ];
        assert_eq!(
            window,
            title_bar.map(|name| format!("core:window:allow-{name}"))
        );
        for permission in &own {
            // Plugin and other system permissions contain a colon, such as "fs:default".
            let command = permission.strip_prefix("allow-").unwrap();
            assert!(
                build.contains(&format!("\"{}\"", command.replace('-', "_"))),
                "{command}"
            );
        }
        assert_eq!(own.len(), 186);
        assert!(capability.get("remote").is_none());
    }

    #[test]
    fn content_security_policy_starts_closed() {
        let config = config();
        let csp = &config["app"]["security"]["csp"];
        assert_eq!(csp["default-src"], "'none'");
        // Tauri's own channel between the window and Rust. It does not leave the app.
        assert_eq!(csp["connect-src"], "ipc: http://ipc.localhost");
        let mut rest = csp.as_object().unwrap().clone();
        rest.remove("connect-src");
        let text = Value::Object(rest).to_string();
        for forbidden in ["unsafe", "http", "*", "data:"] {
            assert!(!text.contains(forbidden), "policy contains {forbidden}");
        }
    }

    #[test]
    fn the_installer_needs_no_administrator_and_downloads_nothing() {
        let config: Value = serde_json::from_str(include_str!("../bundle.conf.json")).unwrap();
        let windows = &config["bundle"]["windows"];
        assert_eq!(windows["webviewInstallMode"]["type"], "skip");
        assert_eq!(windows["nsis"]["installMode"], "currentUser");
    }

    #[test]
    fn the_installer_with_ai_has_everything_that_the_other_one_has() {
        let read = |text: &str| serde_json::from_str::<Value>(text).unwrap()["bundle"].clone();
        let all = read(include_str!("../ai.conf.json"));
        let usual = read(include_str!("../bundle.conf.json"));
        let (all, usual) = (&all["externalBin"], &usual["externalBin"]);
        let (all, usual) = (all.as_array().unwrap(), usual.as_array().unwrap());
        // A list in the second file takes the place of the first one, so it has to name them all again.
        assert!(usual.iter().all(|program| all.contains(program)));
        // The programs that hold the answers model and the speech models.
        assert_eq!(all.len(), usual.len() + 2);
    }

    #[test]
    fn only_app_pages_can_be_shown() {
        assert!(allowed("http://tauri.localhost/", false));
        assert!(allowed("tauri://localhost/", false));
        assert!(allowed("http://localhost:5173/", true));

        assert!(!allowed("http://localhost:5173/", false));
        assert!(!allowed("https://example.com/", true));
        assert!(!allowed("http://tauri.localhost.example.com/", true));
        assert!(!allowed("file:///C:/Windows/", true));
    }
}
