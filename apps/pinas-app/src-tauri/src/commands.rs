use crate::AppState;
use pinas_core::discovery::DiscoverOptions;
use pinas_core::ssh::TerminalChunk;
use pinas_core::{Catalog, PiNasCore};
use pinas_protocol::{
    AddDeviceRequest, AgentChatReply, AgentChatRequest, AgentPreset, AgentProbeResult, AgentProfile, AppInfo,
    AuditEntry, BoardSummary, BootConfig, CloudInitBundle, DeviceId, DeviceInventory, DeviceSummary,
    DiscoveredCandidate, Endpoint, EndpointKind, ErrorInfo, ErrorKind, ExecOutput, FileEntry,
    FlashSupportInfo, FlashWriteOutcome, FlashWriteRequest, FormatDiskRequest, LogQuery, MountRequest,
    NetworkOverview, OsImageEntry, PackageSummary, PairingExport, PairingImportRequest, PowerAction,
    PreconfigOptions, ProbeHostResult, RecipeCheckResult, RecipeDetail, RecipeRunOutcome, RecipeRunRequest,
    RecipeSummary, RecommendedApp, RemovableDisk, SaveAgentProfileRequest, ServiceAction, ServiceInfo,
    SmartHealth, StorageOverview, SystemSettings, TelemetrySnapshot, TerminalEvent, WifiNetwork,
};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        platform: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
    }
}

#[tauri::command]
pub fn list_devices(state: State<'_, AppState>) -> Result<Vec<DeviceSummary>, ErrorInfo> {
    state.core.list_devices()
}

#[tauri::command]
pub async fn discover_devices(
    state: State<'_, AppState>,
    hostname: Option<String>,
    subnet: Option<String>,
) -> Result<Vec<DiscoveredCandidate>, ErrorInfo> {
    Ok(state
        .core
        .discover_devices(DiscoverOptions {
            hostname: hostname.filter(|s| !s.trim().is_empty()),
            mdns_duration: Duration::from_millis(1200),
            tcp_timeout: Duration::from_millis(550),
            subnet_prefix: subnet.filter(|s| !s.trim().is_empty()),
        })
        .await)
}

#[tauri::command]
pub async fn probe_host(
    state: State<'_, AppState>,
    host: String,
    port: Option<u16>,
) -> Result<ProbeHostResult, ErrorInfo> {
    state.core.probe_host(&host, port.unwrap_or(22)).await
}

#[tauri::command]
pub async fn onboard_device(
    state: State<'_, AppState>,
    request: AddDeviceRequest,
) -> Result<DeviceSummary, ErrorInfo> {
    state.core.onboard_device(request).await
}

#[tauri::command]
pub async fn delete_device(state: State<'_, AppState>, device_id: DeviceId) -> Result<bool, ErrorInfo> {
    state.core.delete_device(&device_id).await
}

#[tauri::command]
pub async fn connect_device(
    state: State<'_, AppState>,
    device_id: DeviceId,
) -> Result<DeviceSummary, ErrorInfo> {
    state.core.connect_device(&device_id).await
}

#[tauri::command]
pub async fn disconnect_device(
    state: State<'_, AppState>,
    device_id: DeviceId,
) -> Result<DeviceSummary, ErrorInfo> {
    state.core.disconnect_device(&device_id).await
}

#[tauri::command]
pub fn add_device_endpoint(
    state: State<'_, AppState>,
    device_id: DeviceId,
    kind: EndpointKind,
    host: String,
    port: Option<u16>,
    priority: i32,
) -> Result<DeviceSummary, ErrorInfo> {
    state.core.add_endpoint(
        &device_id,
        Endpoint { kind, host: host.trim().to_owned(), port: port.unwrap_or(22), priority },
    )
}

#[tauri::command]
pub async fn get_inventory(
    state: State<'_, AppState>,
    device_id: DeviceId,
) -> Result<DeviceInventory, ErrorInfo> {
    state.core.collect_inventory(&device_id).await
}

#[tauri::command]
pub fn list_audit(
    state: State<'_, AppState>,
    device_id: Option<DeviceId>,
    limit: Option<usize>,
) -> Result<Vec<AuditEntry>, ErrorInfo> {
    state.core.list_audit(device_id.as_ref(), limit.unwrap_or(50))
}

#[tauri::command]
pub async fn terminal_open(
    app: AppHandle,
    state: State<'_, AppState>,
    device_id: DeviceId,
    cols: u32,
    rows: u32,
) -> Result<String, ErrorInfo> {
    let (sid, shell) = state.core.open_terminal(&device_id, cols, rows).await?;
    let Some(mut rx) = shell.take_output() else {
        return Err(ErrorInfo::new(ErrorKind::Internal, "Terminal output stream unavailable.", None));
    };
    let sid_clone = sid.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(chunk) = rx.recv().await {
            let ev = match chunk {
                TerminalChunk::Data(bytes) => TerminalEvent::Data {
                    session_id: sid_clone.clone(),
                    data: String::from_utf8_lossy(&bytes).into_owned(),
                },
                TerminalChunk::Closed(exit_code) => {
                    TerminalEvent::Closed { session_id: sid_clone.clone(), exit_code }
                }
            };
            let _ = app.emit("terminal-output", &ev);
        }
    });
    Ok(sid)
}

#[tauri::command]
pub async fn terminal_input(
    state: State<'_, AppState>,
    session_id: String,
    data: String,
) -> Result<(), ErrorInfo> {
    state.core.terminal_write(&session_id, data.as_bytes()).await
}

#[tauri::command]
pub async fn terminal_resize(
    state: State<'_, AppState>,
    session_id: String,
    cols: u32,
    rows: u32,
) -> Result<(), ErrorInfo> {
    state.core.terminal_resize(&session_id, cols, rows).await
}

#[tauri::command]
pub async fn terminal_close(state: State<'_, AppState>, session_id: String) -> Result<(), ErrorInfo> {
    state.core.terminal_close(&session_id).await
}

#[tauri::command]
pub fn list_boards() -> Vec<BoardSummary> {
    Catalog::builtin().board_summaries()
}

#[tauri::command]
pub fn list_recipes(board_id: Option<String>) -> Result<Vec<RecipeSummary>, ErrorInfo> {
    let cat = Catalog::builtin();
    let board = match board_id.as_deref() {
        None | Some("") => None,
        Some(id) => Some(cat.boards().get(id).ok_or_else(|| {
            ErrorInfo::new(
                ErrorKind::InvalidInput,
                format!("Unknown board `{id}`."),
                Some("Pick a board from the list."),
            )
        })?),
    };
    Ok(cat.recipe_summaries(board))
}

#[tauri::command]
pub fn identify_board(model: String) -> Option<BoardSummary> {
    Catalog::builtin().boards().identify(&model).map(pinas_core::board_summary)
}

#[tauri::command]
pub fn list_agent_presets() -> Vec<AgentPreset> {
    pinas_core::agent::builtin_presets()
}

// ───────────────────────── Phase 2: Control ─────────────────────────

#[tauri::command]
pub async fn get_telemetry(
    state: State<'_, AppState>,
    device_id: DeviceId,
) -> Result<TelemetrySnapshot, ErrorInfo> {
    state.core.get_telemetry(&device_id).await
}

#[tauri::command]
pub async fn list_services(
    state: State<'_, AppState>,
    device_id: DeviceId,
) -> Result<Vec<ServiceInfo>, ErrorInfo> {
    state.core.list_services(&device_id).await
}

#[tauri::command]
pub async fn control_service(
    state: State<'_, AppState>,
    device_id: DeviceId,
    unit: String,
    action: ServiceAction,
) -> Result<ExecOutput, ErrorInfo> {
    state.core.control_service(&device_id, &unit, action).await
}

#[tauri::command]
pub fn recommended_apps() -> Vec<RecommendedApp> {
    PiNasCore::recommended_apps()
}

#[tauri::command]
pub async fn apt_search(
    state: State<'_, AppState>,
    device_id: DeviceId,
    query: String,
) -> Result<Vec<PackageSummary>, ErrorInfo> {
    state.core.apt_search(&device_id, &query).await
}

#[tauri::command]
pub async fn apt_update(state: State<'_, AppState>, device_id: DeviceId) -> Result<ExecOutput, ErrorInfo> {
    state.core.apt_update(&device_id).await
}

#[tauri::command]
pub async fn apt_upgrade(state: State<'_, AppState>, device_id: DeviceId) -> Result<ExecOutput, ErrorInfo> {
    state.core.apt_upgrade(&device_id).await
}

#[tauri::command]
pub async fn apt_install(
    state: State<'_, AppState>,
    device_id: DeviceId,
    package: String,
) -> Result<ExecOutput, ErrorInfo> {
    state.core.apt_install(&device_id, &package).await
}

#[tauri::command]
pub async fn apt_remove(
    state: State<'_, AppState>,
    device_id: DeviceId,
    package: String,
) -> Result<ExecOutput, ErrorInfo> {
    state.core.apt_remove(&device_id, &package).await
}

#[tauri::command]
pub async fn fetch_logs(
    state: State<'_, AppState>,
    device_id: DeviceId,
    query: LogQuery,
) -> Result<String, ErrorInfo> {
    state.core.fetch_logs(&device_id, &query).await
}

#[tauri::command]
pub async fn power_action(
    state: State<'_, AppState>,
    device_id: DeviceId,
    action: PowerAction,
) -> Result<(), ErrorInfo> {
    state.core.power_action(&device_id, action).await
}

#[tauri::command]
pub async fn wait_for_reconnect(
    state: State<'_, AppState>,
    device_id: DeviceId,
    timeout_secs: Option<u64>,
) -> Result<DeviceSummary, ErrorInfo> {
    state.core.wait_for_reconnect(&device_id, timeout_secs.unwrap_or(90)).await
}

#[tauri::command]
pub async fn files_list(
    state: State<'_, AppState>,
    device_id: DeviceId,
    path: String,
) -> Result<Vec<FileEntry>, ErrorInfo> {
    state.core.files_list(&device_id, &path).await
}

#[tauri::command]
pub async fn files_mkdir(
    state: State<'_, AppState>,
    device_id: DeviceId,
    path: String,
) -> Result<(), ErrorInfo> {
    state.core.files_mkdir(&device_id, &path).await
}

#[tauri::command]
pub async fn files_rename(
    state: State<'_, AppState>,
    device_id: DeviceId,
    old_path: String,
    new_path: String,
) -> Result<(), ErrorInfo> {
    state.core.files_rename(&device_id, &old_path, &new_path).await
}

#[tauri::command]
pub async fn files_delete(
    state: State<'_, AppState>,
    device_id: DeviceId,
    path: String,
    is_dir: bool,
) -> Result<(), ErrorInfo> {
    state.core.files_delete(&device_id, &path, is_dir).await
}

#[tauri::command]
pub async fn files_read_text(
    state: State<'_, AppState>,
    device_id: DeviceId,
    path: String,
) -> Result<String, ErrorInfo> {
    state.core.files_read_text(&device_id, &path).await
}

#[tauri::command]
pub async fn files_write_text(
    state: State<'_, AppState>,
    device_id: DeviceId,
    path: String,
    content: String,
) -> Result<(), ErrorInfo> {
    state.core.files_write_text(&device_id, &path, &content).await
}

#[tauri::command]
pub async fn files_download(
    state: State<'_, AppState>,
    device_id: DeviceId,
    remote_path: String,
    local_path: String,
) -> Result<u64, ErrorInfo> {
    state.core.files_download(&device_id, &remote_path, &local_path).await
}

#[tauri::command]
pub async fn files_upload(
    state: State<'_, AppState>,
    device_id: DeviceId,
    local_path: String,
    remote_path: String,
) -> Result<u64, ErrorInfo> {
    state.core.files_upload(&device_id, &local_path, &remote_path).await
}

#[tauri::command]
pub async fn read_boot_config(
    state: State<'_, AppState>,
    device_id: DeviceId,
) -> Result<BootConfig, ErrorInfo> {
    state.core.read_boot_config(&device_id).await
}

#[tauri::command]
pub async fn save_boot_config(
    state: State<'_, AppState>,
    device_id: DeviceId,
    raw: String,
) -> Result<BootConfig, ErrorInfo> {
    state.core.save_boot_config(&device_id, &raw).await
}

#[tauri::command]
pub async fn restore_boot_config(
    state: State<'_, AppState>,
    device_id: DeviceId,
    backup_name: String,
) -> Result<BootConfig, ErrorInfo> {
    state.core.restore_boot_config(&device_id, &backup_name).await
}

#[tauri::command]
pub async fn read_system_settings(
    state: State<'_, AppState>,
    device_id: DeviceId,
) -> Result<SystemSettings, ErrorInfo> {
    state.core.read_system_settings(&device_id).await
}

#[tauri::command]
pub async fn set_hostname(
    state: State<'_, AppState>,
    device_id: DeviceId,
    hostname: String,
) -> Result<SystemSettings, ErrorInfo> {
    state.core.set_hostname(&device_id, &hostname).await
}

#[tauri::command]
pub async fn set_timezone(
    state: State<'_, AppState>,
    device_id: DeviceId,
    timezone: String,
) -> Result<SystemSettings, ErrorInfo> {
    state.core.set_timezone(&device_id, &timezone).await
}

#[tauri::command]
pub async fn set_wifi_country(
    state: State<'_, AppState>,
    device_id: DeviceId,
    country_code: String,
) -> Result<SystemSettings, ErrorInfo> {
    state.core.set_wifi_country(&device_id, &country_code).await
}

#[tauri::command]
pub async fn change_user_password(
    state: State<'_, AppState>,
    device_id: DeviceId,
    new_password: String,
) -> Result<(), ErrorInfo> {
    state.core.change_user_password(&device_id, &new_password).await
}

// ───────────────────────── Phase 3: Recipes & Network ─────────────────────────

#[tauri::command]
pub fn recipe_detail(
    state: State<'_, AppState>,
    recipe_id: String,
    board_id: Option<String>,
    hostname: Option<String>,
) -> Result<RecipeDetail, ErrorInfo> {
    state.core.recipe_detail(&recipe_id, board_id.as_deref(), hostname.as_deref().unwrap_or("pi"))
}

#[tauri::command]
pub async fn check_recipe(
    state: State<'_, AppState>,
    device_id: DeviceId,
    recipe_id: String,
) -> Result<RecipeCheckResult, ErrorInfo> {
    state.core.check_recipe(&device_id, &recipe_id).await
}

#[tauri::command]
pub async fn run_recipe(
    state: State<'_, AppState>,
    device_id: DeviceId,
    request: RecipeRunRequest,
) -> Result<RecipeRunOutcome, ErrorInfo> {
    state.core.run_recipe(&device_id, request).await
}

#[tauri::command]
pub async fn network_overview(
    state: State<'_, AppState>,
    device_id: DeviceId,
) -> Result<NetworkOverview, ErrorInfo> {
    state.core.network_overview(&device_id).await
}

#[tauri::command]
pub async fn wifi_scan(
    state: State<'_, AppState>,
    device_id: DeviceId,
) -> Result<Vec<WifiNetwork>, ErrorInfo> {
    state.core.wifi_scan(&device_id).await
}

#[tauri::command]
pub async fn wifi_connect(
    state: State<'_, AppState>,
    device_id: DeviceId,
    ssid: String,
    password: Option<String>,
    hidden: Option<bool>,
) -> Result<RecipeRunOutcome, ErrorInfo> {
    state.core.wifi_connect(&device_id, &ssid, password.as_deref(), hidden.unwrap_or(false)).await
}

#[tauri::command]
pub async fn wifi_forget(
    state: State<'_, AppState>,
    device_id: DeviceId,
    name: String,
) -> Result<(), ErrorInfo> {
    state.core.wifi_forget(&device_id, &name).await
}

// ───────────────────────── Phase 4: Pluggable AI Agents ─────────────────────────

#[tauri::command]
pub fn list_agent_profiles(
    state: State<'_, AppState>,
    device_id: DeviceId,
) -> Result<Vec<AgentProfile>, ErrorInfo> {
    state.core.list_agent_profiles(&device_id)
}

#[tauri::command]
pub fn save_agent_profile(
    state: State<'_, AppState>,
    request: SaveAgentProfileRequest,
) -> Result<AgentProfile, ErrorInfo> {
    state.core.save_agent_profile(request)
}

#[tauri::command]
pub fn delete_agent_profile(
    state: State<'_, AppState>,
    device_id: DeviceId,
    profile_id: String,
) -> Result<bool, ErrorInfo> {
    state.core.delete_agent_profile(&device_id, &profile_id)
}

#[tauri::command]
pub async fn agent_probe(
    state: State<'_, AppState>,
    device_id: DeviceId,
    profile_id: String,
) -> Result<AgentProbeResult, ErrorInfo> {
    state.core.agent_probe(&device_id, &profile_id).await
}

#[tauri::command]
pub async fn agent_chat(
    state: State<'_, AppState>,
    device_id: DeviceId,
    request: AgentChatRequest,
) -> Result<AgentChatReply, ErrorInfo> {
    state.core.agent_chat(&device_id, request).await
}

#[tauri::command]
pub async fn zeroclaw_status(state: State<'_, AppState>, device_id: DeviceId) -> Result<String, ErrorInfo> {
    state.core.zeroclaw_status(&device_id).await
}

// ───────────────────────── Phase 5: NAS & Storage ─────────────────────────

#[tauri::command]
pub async fn storage_overview(
    state: State<'_, AppState>,
    device_id: DeviceId,
) -> Result<StorageOverview, ErrorInfo> {
    state.core.storage_overview(&device_id).await
}

#[tauri::command]
pub async fn format_disk(
    state: State<'_, AppState>,
    device_id: DeviceId,
    request: FormatDiskRequest,
) -> Result<(), ErrorInfo> {
    state.core.format_disk(&device_id, request).await
}

#[tauri::command]
pub async fn mount_partition(
    state: State<'_, AppState>,
    device_id: DeviceId,
    request: MountRequest,
) -> Result<(), ErrorInfo> {
    state.core.mount_partition(&device_id, request).await
}

#[tauri::command]
pub async fn unmount_partition(
    state: State<'_, AppState>,
    device_id: DeviceId,
    mountpoint: String,
    remove_fstab: bool,
) -> Result<(), ErrorInfo> {
    state.core.unmount_partition(&device_id, &mountpoint, remove_fstab).await
}

#[tauri::command]
pub async fn smart_health(
    state: State<'_, AppState>,
    device_id: DeviceId,
    device_path: String,
) -> Result<SmartHealth, ErrorInfo> {
    state.core.smart_health(&device_id, &device_path).await
}

#[tauri::command]
pub async fn samba_remove_share(
    state: State<'_, AppState>,
    device_id: DeviceId,
    share_name: String,
) -> Result<(), ErrorInfo> {
    state.core.samba_remove_share(&device_id, &share_name).await
}

// ───────────────────────── Phase 6: Flash & Provisioning ─────────────────────────

#[tauri::command]
pub fn flash_support() -> FlashSupportInfo {
    PiNasCore::flash_support()
}

#[tauri::command]
pub async fn flash_os_catalog(board_id: Option<String>) -> Result<(Vec<OsImageEntry>, bool), ErrorInfo> {
    Ok(PiNasCore::flash_os_catalog(board_id.as_deref()).await)
}

#[tauri::command]
pub fn flash_removable_disks() -> Result<Vec<RemovableDisk>, ErrorInfo> {
    PiNasCore::flash_removable_disks()
}

#[tauri::command]
pub fn flash_preview_cloud_init(options: PreconfigOptions) -> Result<CloudInitBundle, ErrorInfo> {
    PiNasCore::flash_preview_cloud_init(&options)
}

#[tauri::command]
pub fn flash_apply_preconfig(
    state: State<'_, AppState>,
    boot_dir: String,
    options: PreconfigOptions,
) -> Result<FlashWriteOutcome, ErrorInfo> {
    state.core.flash_apply_preconfig(&boot_dir, &options)
}

#[tauri::command]
pub async fn flash_write_disk(
    state: State<'_, AppState>,
    request: FlashWriteRequest,
) -> Result<FlashWriteOutcome, ErrorInfo> {
    state.core.flash_write_disk(&request).await
}

// ───────────────────────── Phase 7: Mobile QR Pairing ─────────────────────────

#[tauri::command]
pub fn export_pairing(
    state: State<'_, AppState>,
    device_id: DeviceId,
    ttl_secs: Option<u64>,
) -> Result<PairingExport, ErrorInfo> {
    state.core.export_pairing(&device_id, ttl_secs.unwrap_or(300))
}

#[tauri::command]
pub fn import_pairing(
    state: State<'_, AppState>,
    request: PairingImportRequest,
) -> Result<DeviceSummary, ErrorInfo> {
    state.core.import_pairing(request)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pinas_core::store::{MemoryVault, Store};
    use std::sync::Arc;

    #[test]
    fn core_and_catalog_commands_work() {
        let store = Store::open_in_memory().unwrap();
        let core = PiNasCore::with_store_and_vault(store, Arc::new(MemoryVault::default()));
        assert!(core.list_devices().unwrap().is_empty());
        assert!(list_boards().len() >= 10);
        assert!(list_recipes(Some("pi-zero-2-w".into())).unwrap().iter().all(|r| r.compat.is_some()));
        assert!(list_recipes(Some("nope".into())).is_err());
        assert_eq!(identify_board("Raspberry Pi Zero 2 W Rev 1.0".into()).unwrap().id, "pi-zero-2-w");
        let presets = list_agent_presets();
        assert_eq!(presets.len(), 5);
        assert!(presets.iter().any(|p| p.id == "zeroclaw"));
        assert!(presets.iter().any(|p| p.id == "ollama"));
        assert!(!recommended_apps().is_empty());
    }
}
