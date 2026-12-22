//! Tauri v2 native desktop and Android wrapper for Salo.

#[tauri::command]
fn core_activity_count() -> usize {
    salo_core::BUILT_IN_ACTIVITIES.len()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![core_activity_count]);

    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());

    builder
        .run(tauri::generate_context!())
        .expect("error while running Salo application");
}
