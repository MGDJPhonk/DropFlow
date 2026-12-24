mod commands;
mod db;
mod media;
mod render;

use std::sync::Arc;
use tauri::Manager;
use render::queue::QueueState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_os::init())
        .setup(|app| {
            let handle = app.handle().clone();
            db::init(&handle)?;
            {
                let data_dir = db::app_data_dir(&handle)?;
                let ffmpeg_mode = db::get_setting(&db::conn(&app.state::<db::Db>()), "ffmpeg_source")
                    .and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
                    .and_then(|v| v.as_str().map(|s| s.to_string()))
                    .unwrap_or_else(|| "auto".into());
                media::ffmpeg::configure(&data_dir, &ffmpeg_mode);
                let paused = db::get_setting(&db::conn(&app.state::<db::Db>()), "queue_paused")
                    .and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                app.manage(Arc::new(QueueState::new(paused)));
            }
            render::queue::startup_recovery(&handle);
            let reminder_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    if let Some(db_state) = reminder_handle.try_state::<db::Db>() {
                        let _ = commands::reminders::fire_due_notifications(reminder_handle.clone(), db_state);
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::projects::list_projects,
            commands::projects::create_project,
            commands::projects::get_project,
            commands::projects::update_project,
            commands::projects::delete_project,
            commands::settings::get_settings,
            commands::settings::get_settings_raw,
            commands::settings::set_setting,
            commands::settings::get_app_info,
            commands::hooks::list_hooks,
            commands::hooks::add_hook,
            commands::hooks::update_hook,
            commands::hooks::delete_hook,
            commands::audio::import_audio_file,
            commands::audio::list_audio_sources,
            commands::audio::delete_audio_source,
            commands::audio_variants::create_audio_variant,
            commands::audio_variants::locate_media_tools,
            commands::system::get_system_status,
            commands::system::complete_onboarding,
            commands::lyrics::get_lyrics,
            commands::lyrics::save_lyrics,
            commands::lyrics::import_srt,
            commands::lyrics::export_srt,
            commands::lyrics_io::import_srt_file,
            commands::lyrics_io::export_srt_file,
            commands::render::create_render_job,
            commands::render::list_render_jobs,
            commands::render::enqueue_render_batch,
            commands::render::cancel_render_job,
            commands::render::retry_render_job,
            commands::render::pause_render_queue,
            commands::render::resume_render_queue,
            commands::render::get_queue_status,
            commands::videos::list_videos,
            commands::footage::import_footage_file,
            commands::footage::list_footage,
            commands::calendar::list_calendar_entries,
            commands::calendar::upsert_calendar_entry,
            commands::calendar::delete_calendar_entry,
            commands::calendar::list_due_reminders,
            commands::templates::list_templates,
            commands::templates::save_template,
            commands::templates::delete_template,
            commands::templates::export_template_file,
            commands::templates::import_template_file,
            commands::package::export_project_package,
            commands::package::import_project_package,
            commands::diagnostics::export_diagnostics,
            commands::diagnostics::detect_hwaccel,
            commands::tools::get_ffmpeg_manager_status,
            commands::tools::download_managed_ffmpeg,
            commands::tools::set_ffmpeg_source,
            commands::whisper::list_whisper_models,
            commands::whisper::download_whisper_model,
            commands::whisper::delete_whisper_model,
            commands::whisper::get_whisper_runtime_status,
            commands::whisper::download_whisper_runtime,
            commands::whisper::transcribe_audio,
            commands::pixabay::pixabay_search,
            commands::pixabay::pixabay_download,
            commands::subtitle_styles::list_subtitle_styles,
            commands::subtitle_styles::save_subtitle_style,
            commands::subtitle_styles::delete_subtitle_style,
            commands::subtitle_styles::get_active_subtitle_style,
            commands::subtitle_styles::set_active_subtitle_style,
            commands::subtitle_styles::list_system_fonts,
            commands::subtitle_styles::render_subtitle_preview,
            commands::timeline::get_timeline,
            commands::timeline::save_timeline,
            commands::timeline::validate_timeline,
            commands::reminders::sync_reminder_notifications,
            commands::reminders::list_scheduled_notifications,
            commands::reminders::fire_due_notifications,
            commands::updater::check_for_updates,
            commands::updater::dismiss_update,
            commands::updater::download_update,
            commands::updater::open_installer,
            commands::recovery::save_autosave,
            commands::recovery::get_autosave,
            commands::recovery::clear_autosave,
            commands::recovery::find_missing_media,
            commands::recovery::relink_media,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
