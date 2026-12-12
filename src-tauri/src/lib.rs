mod commands;
mod error;

use std::sync::atomic::Ordering;
use tauri::Manager as _;

use commands::AppState;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::default())
        .setup(|app| {
            if let Ok(res_dir) = app.path().resource_dir() {
                let lib_name = minrasterpdf_core::renderer::PDFIUM_LIB_NAME;
                for rel in [
                    res_dir.join("resources").join("libs").join(lib_name),
                    res_dir.join("libs").join(lib_name),
                    res_dir.join(lib_name),
                ] {
                    if rel.is_file() {
                        minrasterpdf_core::renderer::set_pdfium_hint(rel);
                        break;
                    }
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::doctor_status,
            commands::inspect_pdfs,
            commands::start_batch_compress,
            commands::cancel_compression,
            commands::render_compare_pair,
            commands::render_compare_pair_bin,
            commands::open_output_file,
            commands::save_report_file,
        ])
        .on_window_event(|window, event| {
            if matches!(
                event,
                tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed
            ) {
                let state = window.state::<AppState>();
                state.cancel_flag.store(true, Ordering::SeqCst);
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running minRasterPDF desktop application");
}
