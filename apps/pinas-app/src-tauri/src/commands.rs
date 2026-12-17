use crate::AppState;
use pinas_core::Catalog;
use pinas_core::discovery::DiscoverOptions;
use pinas_core::ssh::TerminalChunk;
use pinas_protocol::{
    AddDeviceRequest, AppInfo, AuditEntry, BoardSummary, DeviceId, DeviceInventory, DeviceSummary,
    DiscoveredCandidate, Endpoint, EndpointKind, ErrorInfo, ErrorKind, ProbeHostResult, RecipeSummary,
    TerminalEvent,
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

#[cfg(test)]
mod tests {
    use super::*;
    use pinas_core::PiNasCore;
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
    }
}
