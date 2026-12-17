use pinas_core::Catalog;
use pinas_protocol::{
    AppInfo, BoardSummary, ConnectionState, DeviceId, DeviceSummary, Endpoint, EndpointKind, ErrorInfo,
    ErrorKind, RecipeSummary,
};

#[tauri::command]
pub fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        platform: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
    }
}

/// Phase 0: demo devices so the UI can be built against real types.
/// Phase 1 replaces this with `DeviceManager` (SQLite + keychain).
#[tauri::command]
pub fn list_devices() -> Vec<DeviceSummary> {
    let ep = |kind, host: &str, priority| Endpoint { kind, host: host.to_owned(), port: 22, priority };
    vec![
        DeviceSummary {
            id: DeviceId(uuid::Uuid::from_u128(0x7069_6e61_7300_0000_0000_0000_0000_0001)),
            name: "RP (Zero 2 W)".into(),
            board_id: Some("pi-zero-2-w".into()),
            board_name: Some("Raspberry Pi Zero 2 W".into()),
            hostname: "RP".into(),
            os: Some("Debian 13 (trixie), Pi OS Lite 64-bit".into()),
            state: ConnectionState::Idle,
            endpoints: vec![
                ep(EndpointKind::Usb, "10.55.0.1", 10),
                ep(EndpointKind::Lan, "RP.local", 20),
                ep(EndpointKind::Ap, "192.168.4.1", 30),
            ],
            demo: true,
        },
        DeviceSummary {
            id: DeviceId(uuid::Uuid::from_u128(0x7069_6e61_7300_0000_0000_0000_0000_0002)),
            name: "Home NAS".into(),
            board_id: Some("pi-5".into()),
            board_name: Some("Raspberry Pi 5".into()),
            hostname: "nas".into(),
            os: Some("Debian 13 (trixie)".into()),
            state: ConnectionState::Connected { endpoint: ep(EndpointKind::Lan, "nas.local", 20) },
            endpoints: vec![ep(EndpointKind::Lan, "nas.local", 20)],
            demo: true,
        },
    ]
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

    #[test]
    fn commands_return_data() {
        assert!(!list_devices().is_empty());
        assert!(list_boards().len() >= 10);
        assert!(list_recipes(Some("pi-zero-2-w".into())).unwrap().iter().all(|r| r.compat.is_some()));
        assert!(list_recipes(Some("nope".into())).is_err());
        assert_eq!(identify_board("Raspberry Pi Zero 2 W Rev 1.0".into()).unwrap().id, "pi-zero-2-w");
    }
}
