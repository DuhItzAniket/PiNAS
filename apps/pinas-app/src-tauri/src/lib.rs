//! PiNAS Tauri backend.
//!
//! Commands are thin adapters: they call [`PiNasCore`] and return
//! `pinas-protocol` types, which the Leptos UI deserializes with the very same
//! definitions.

mod commands;

use pinas_core::PiNasCore;
#[cfg(not(target_os = "android"))]
use pinas_core::store::default_vault;
use pinas_core::store::{MemoryVault, Store};
use std::sync::Arc;
use tauri::Manager;

/// Managed Tauri state shared across all commands.
pub struct AppState {
    pub core: Arc<PiNasCore>,
}

fn init_vault(app_data_dir: &std::path::Path) -> Arc<dyn pinas_core::store::SecretVault> {
    #[cfg(target_os = "android")]
    {
        use pinas_core::store::EncryptedFileVault;
        let vault_path = app_data_dir.join("vault.enc");
        if let Ok(v) = EncryptedFileVault::open_with_env_key(&vault_path, "PINAS_ANDROID_VAULT_KEY") {
            return Arc::new(v);
        }
        // Fallback only if launched outside MainActivity (e.g. headless test harness):
        // generate a random 32-byte key stored with 0600 permissions inside app_data_dir.
        let key_path = app_data_dir.join("vault.key");
        let key_bytes: Option<[u8; 32]> = if let Ok(existing) = std::fs::read(&key_path) {
            existing.try_into().ok()
        } else {
            let mut fresh = [0u8; 32];
            let _ = std::fs::create_dir_all(app_data_dir);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let u1 = uuid::Uuid::new_v4();
            let u2 = uuid::Uuid::new_v4();
            fresh[..16].copy_from_slice(u1.as_bytes());
            fresh[16..].copy_from_slice(u2.as_bytes());
            fresh[0] ^= (now & 0xff) as u8;
            let _ = std::fs::write(&key_path, fresh);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let _ = std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600));
            }
            Some(fresh)
        };
        if let Some(k) = key_bytes
            && let Ok(v) = EncryptedFileVault::open(&vault_path, k)
        {
            return Arc::new(v);
        }
        Arc::new(MemoryVault::default())
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app_data_dir;
        default_vault()
    }
}

fn init_core(app_data_dir: Option<std::path::PathBuf>) -> Arc<PiNasCore> {
    if let Some(dir) = app_data_dir
        && let Ok(store) = Store::open(&dir.join("pinas.db"))
    {
        return Arc::new(PiNasCore::with_store_and_vault(store, init_vault(&dir)));
    }
    match PiNasCore::open_default() {
        Ok(core) => Arc::new(core),
        Err(_) => {
            let store = Store::open_in_memory().expect("in-memory sqlite");
            Arc::new(PiNasCore::with_store_and_vault(store, Arc::new(MemoryVault::default())))
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app.path().app_data_dir().ok();
            app.manage(AppState { core: init_core(data_dir) });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::list_devices,
            commands::discover_devices,
            commands::probe_host,
            commands::onboard_device,
            commands::delete_device,
            commands::connect_device,
            commands::disconnect_device,
            commands::add_device_endpoint,
            commands::get_inventory,
            commands::list_audit,
            commands::terminal_open,
            commands::terminal_input,
            commands::terminal_resize,
            commands::terminal_close,
            commands::list_boards,
            commands::list_recipes,
            commands::identify_board,
            commands::list_agent_presets,
            commands::get_telemetry,
            commands::list_services,
            commands::control_service,
            commands::recommended_apps,
            commands::apt_search,
            commands::apt_update,
            commands::apt_upgrade,
            commands::apt_install,
            commands::apt_remove,
            commands::fetch_logs,
            commands::power_action,
            commands::wait_for_reconnect,
            commands::files_list,
            commands::files_mkdir,
            commands::files_rename,
            commands::files_delete,
            commands::files_read_text,
            commands::files_write_text,
            commands::files_download,
            commands::files_upload,
            commands::read_boot_config,
            commands::save_boot_config,
            commands::restore_boot_config,
            commands::read_system_settings,
            commands::set_hostname,
            commands::set_timezone,
            commands::set_wifi_country,
            commands::change_user_password,
            commands::recipe_detail,
            commands::check_recipe,
            commands::run_recipe,
            commands::network_overview,
            commands::wifi_scan,
            commands::wifi_connect,
            commands::wifi_forget,
            commands::list_agent_profiles,
            commands::save_agent_profile,
            commands::delete_agent_profile,
            commands::agent_probe,
            commands::agent_chat,
            commands::zeroclaw_status,
            commands::storage_overview,
            commands::format_disk,
            commands::mount_partition,
            commands::unmount_partition,
            commands::smart_health,
            commands::samba_remove_share,
            commands::flash_support,
            commands::flash_os_catalog,
            commands::flash_removable_disks,
            commands::flash_preview_cloud_init,
            commands::flash_apply_preconfig,
            commands::flash_write_disk,
            commands::export_pairing,
            commands::import_pairing,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PiNAS");
}
