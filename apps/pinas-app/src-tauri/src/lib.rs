//! PiNAS Tauri backend.
//!
//! Commands are thin adapters: they call `pinas-core` and return `pinas-protocol`
//! types, which the Leptos UI deserializes with the very same definitions.

mod commands;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::list_devices,
            commands::list_boards,
            commands::list_recipes,
            commands::identify_board,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PiNAS");
}
