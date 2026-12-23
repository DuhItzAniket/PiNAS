//! SQLite persistence for devices, endpoints, credential refs, host keys, and audit logs.
//!
//! Secrets (SSH private keys, passwords, API keys) are **never** stored here;
//! only their [`crate::SecretRef`] pointers live in `credentials`.

use directories::ProjectDirs;
use jiff::Timestamp;
use pinas_protocol::{
    AgentProfile, AgentTransportKind, AuditEntry, AuthMethod, DeviceId, DeviceInventory, Endpoint,
    EndpointKind,
};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use uuid::Uuid;

const SCHEMA_V1: &str = r#"
CREATE TABLE IF NOT EXISTS schema_migrations (
    version     INTEGER PRIMARY KEY,
    applied_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS devices (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    board_id    TEXT,
    os_release  TEXT,
    arch        TEXT,
    hostname    TEXT NOT NULL,
    tags_json   TEXT NOT NULL DEFAULT '[]',
    created_at  TEXT NOT NULL,
    last_seen   TEXT
);

CREATE TABLE IF NOT EXISTS endpoints (
    id          TEXT PRIMARY KEY,
    device_id   TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
    kind        TEXT NOT NULL,
    host        TEXT NOT NULL,
    port        INTEGER NOT NULL DEFAULT 22,
    priority    INTEGER NOT NULL,
    last_ok     TEXT,
    UNIQUE(device_id, kind, host, port)
);

CREATE TABLE IF NOT EXISTS credentials (
    device_id            TEXT PRIMARY KEY REFERENCES devices(id) ON DELETE CASCADE,
    username             TEXT NOT NULL,
    auth_method          TEXT NOT NULL,
    vault_ref            TEXT NOT NULL,
    sudo_password_stored INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS host_keys (
    id                  TEXT PRIMARY KEY,
    device_id           TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
    algorithm           TEXT NOT NULL,
    sha256_fingerprint  TEXT NOT NULL,
    first_seen          TEXT NOT NULL,
    UNIQUE(device_id, algorithm)
);

CREATE TABLE IF NOT EXISTS audit_events (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    device_id   TEXT REFERENCES devices(id) ON DELETE SET NULL,
    action      TEXT NOT NULL,
    command     TEXT NOT NULL,
    exit_code   INTEGER,
    created_at  TEXT NOT NULL
);
"#;

const SCHEMA_V2: &str = r#"
CREATE TABLE IF NOT EXISTS agent_profiles (
    id              TEXT PRIMARY KEY,
    device_id       TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
    preset_id       TEXT NOT NULL,
    name            TEXT NOT NULL,
    transport       TEXT NOT NULL,
    command         TEXT,
    endpoint        TEXT,
    model           TEXT,
    via_ssh_tunnel  INTEGER NOT NULL DEFAULT 0,
    api_key_stored  INTEGER NOT NULL DEFAULT 0,
    is_default      INTEGER NOT NULL DEFAULT 0,
    created_at      TEXT NOT NULL
);
"#;

/// Errors from the SQLite store.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// Underlying SQLite error.
    #[error("database error: {0}")]
    Sql(#[from] rusqlite::Error),
    /// Filesystem / directory resolution failure.
    #[error("storage path error: {0}")]
    Io(String),
    /// Corrupted row data.
    #[error("corrupt database record: {0}")]
    Corrupt(String),
    /// Mutex poisoned.
    #[error("store lock poisoned")]
    Lock,
}

/// Device metadata stored in SQLite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredDevice {
    /// Stable device UUID.
    pub id: DeviceId,
    /// User-chosen display name.
    pub name: String,
    /// Matched board id (e.g. `pi-zero-2-w`).
    pub board_id: Option<String>,
    /// Pretty OS string (e.g. `Debian GNU/Linux 13 (trixie)`).
    pub os_release: Option<String>,
    /// Architecture (`aarch64`, `armv7`, ...).
    pub arch: Option<String>,
    /// Hostname.
    pub hostname: String,
    /// Creation timestamp (RFC3339).
    pub created_at: String,
    /// Last successful contact timestamp (RFC3339).
    pub last_seen: Option<String>,
}

/// Credential metadata (no secret material).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredCredential {
    /// Associated device.
    pub device_id: DeviceId,
    /// SSH login username.
    pub username: String,
    /// Authentication method.
    pub auth_method: AuthMethod,
    /// Vault key reference (never the secret itself).
    pub vault_ref: String,
    /// Whether a sudo password is stored in the vault.
    pub sudo_password_stored: bool,
}

/// Trusted SSH host-key record (TOFU).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredHostKey {
    /// Associated device.
    pub device_id: DeviceId,
    /// Algorithm (e.g. `ssh-ed25519`).
    pub algorithm: String,
    /// SHA256 fingerprint (`SHA256:...`).
    pub sha256_fingerprint: String,
    /// First trusted timestamp.
    pub first_seen: String,
}

/// Thread-safe SQLite store.
pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    /// Default on-disk database path for the current OS.
    pub fn default_path() -> Result<PathBuf, StoreError> {
        let dirs = ProjectDirs::from("io.github", "DuhItzAniket", "PiNAS")
            .ok_or_else(|| StoreError::Io("could not determine application data directory".into()))?;
        Ok(dirs.data_local_dir().join("pinas.db"))
    }

    /// Open (or create) the database at [`Self::default_path`].
    pub fn open_default() -> Result<Self, StoreError> {
        let path = Self::default_path()?;
        Self::open(&path)
    }

    /// Open (or create) a database at `path`.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| StoreError::Io(e.to_string()))?;
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    /// Open an isolated in-memory database (for unit/integration tests).
    pub fn open_in_memory() -> Result<Self, StoreError> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self, StoreError> {
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
        let version: i64 = conn
            .query_row(
                "SELECT CASE WHEN EXISTS (SELECT 1 FROM sqlite_master WHERE type='table' AND name='schema_migrations') THEN COALESCE((SELECT MAX(version) FROM schema_migrations), 0) ELSE 0 END",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if version < 1 {
            conn.execute_batch(SCHEMA_V1)?;
            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (1, ?1)",
                params![now_rfc3339()],
            )?;
        }
        if version < 2 {
            conn.execute_batch(SCHEMA_V2)?;
            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (2, ?1)",
                params![now_rfc3339()],
            )?;
        }
        Ok(Self { conn: Mutex::new(conn) })
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>, StoreError> {
        self.conn.lock().map_err(|_| StoreError::Lock)
    }

    /// Insert or update a device row.
    pub fn upsert_device(&self, dev: &StoredDevice) -> Result<(), StoreError> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO devices (id, name, board_id, os_release, arch, hostname, created_at, last_seen)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               board_id = excluded.board_id,
               os_release = excluded.os_release,
               arch = excluded.arch,
               hostname = excluded.hostname,
               last_seen = COALESCE(excluded.last_seen, devices.last_seen)",
            params![
                dev.id.0.to_string(),
                dev.name,
                dev.board_id,
                dev.os_release,
                dev.arch,
                dev.hostname,
                dev.created_at,
                dev.last_seen
            ],
        )?;
        Ok(())
    }

    /// List all saved devices, ordered by creation time.
    pub fn list_devices(&self) -> Result<Vec<StoredDevice>, StoreError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, board_id, os_release, arch, hostname, created_at, last_seen
             FROM devices ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], row_to_device)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Fetch a device by UUID.
    pub fn get_device(&self, id: &DeviceId) -> Result<Option<StoredDevice>, StoreError> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, name, board_id, os_release, arch, hostname, created_at, last_seen
             FROM devices WHERE id = ?1",
            params![id.0.to_string()],
            row_to_device,
        )
        .optional()
        .map_err(Into::into)
    }

    /// Find a device by UUID string, exact name, or exact hostname (case-insensitive).
    pub fn find_device_by_name_or_id(&self, query: &str) -> Result<Option<StoredDevice>, StoreError> {
        if let Ok(uuid) = Uuid::parse_str(query.trim())
            && let Some(d) = self.get_device(&DeviceId(uuid))?
        {
            return Ok(Some(d));
        }
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, name, board_id, os_release, arch, hostname, created_at, last_seen
             FROM devices WHERE LOWER(name) = LOWER(?1) OR LOWER(hostname) = LOWER(?1) LIMIT 1",
            params![query.trim()],
            row_to_device,
        )
        .optional()
        .map_err(Into::into)
    }

    /// Delete a device (cascades to endpoints, credentials, host keys).
    pub fn delete_device(&self, id: &DeviceId) -> Result<bool, StoreError> {
        let conn = self.lock()?;
        let rows = conn.execute("DELETE FROM devices WHERE id = ?1", params![id.0.to_string()])?;
        Ok(rows > 0)
    }

    /// Update board, OS, arch, and hostname from a live inventory check.
    pub fn update_device_inventory(&self, id: &DeviceId, inv: &DeviceInventory) -> Result<(), StoreError> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE devices
             SET board_id = COALESCE(?2, board_id),
                 os_release = COALESCE(?3, os_release),
                 arch = COALESCE(?4, arch),
                 hostname = ?5,
                 last_seen = ?6
             WHERE id = ?1",
            params![
                id.0.to_string(),
                inv.board_id,
                inv.os_pretty,
                inv.arch.map(|a| a.as_str().to_owned()),
                inv.hostname,
                now_rfc3339()
            ],
        )?;
        Ok(())
    }

    /// Record a successful contact timestamp.
    pub fn touch_last_seen(&self, id: &DeviceId) -> Result<(), StoreError> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE devices SET last_seen = ?2 WHERE id = ?1",
            params![id.0.to_string(), now_rfc3339()],
        )?;
        Ok(())
    }

    /// Add or update an endpoint for a device.
    pub fn add_endpoint(&self, device_id: &DeviceId, ep: &Endpoint) -> Result<(), StoreError> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO endpoints (id, device_id, kind, host, port, priority)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(device_id, kind, host, port) DO UPDATE SET
               priority = excluded.priority",
            params![
                Uuid::new_v4().to_string(),
                device_id.0.to_string(),
                kind_to_str(ep.kind),
                ep.host,
                i64::from(ep.port),
                ep.priority
            ],
        )?;
        Ok(())
    }

    /// List endpoints for a device ordered by ascending priority (lowest tried first).
    pub fn list_endpoints(&self, device_id: &DeviceId) -> Result<Vec<Endpoint>, StoreError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT kind, host, port, priority
             FROM endpoints WHERE device_id = ?1
             ORDER BY priority ASC, host ASC",
        )?;
        let rows = stmt.query_map(params![device_id.0.to_string()], |r| {
            let kind_s: String = r.get(0)?;
            let host: String = r.get(1)?;
            let port: i64 = r.get(2)?;
            let priority: i32 = r.get(3)?;
            Ok((kind_s, host, port, priority))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (kind_s, host, port, priority) = row?;
            let kind = str_to_kind(&kind_s)?;
            let port =
                u16::try_from(port).map_err(|_| StoreError::Corrupt(format!("invalid port {port}")))?;
            out.push(Endpoint { kind, host, port, priority });
        }
        Ok(out)
    }

    /// Mark an endpoint as recently reachable.
    pub fn mark_endpoint_ok(&self, device_id: &DeviceId, ep: &Endpoint) -> Result<(), StoreError> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE endpoints SET last_ok = ?5
             WHERE device_id = ?1 AND kind = ?2 AND host = ?3 AND port = ?4",
            params![
                device_id.0.to_string(),
                kind_to_str(ep.kind),
                ep.host,
                i64::from(ep.port),
                now_rfc3339()
            ],
        )?;
        Ok(())
    }

    /// Store or update credential metadata.
    pub fn set_credential(&self, cred: &StoredCredential) -> Result<(), StoreError> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO credentials (device_id, username, auth_method, vault_ref, sudo_password_stored)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(device_id) DO UPDATE SET
               username = excluded.username,
               auth_method = excluded.auth_method,
               vault_ref = excluded.vault_ref,
               sudo_password_stored = excluded.sudo_password_stored",
            params![
                cred.device_id.0.to_string(),
                cred.username,
                auth_to_str(cred.auth_method),
                cred.vault_ref,
                i32::from(cred.sudo_password_stored)
            ],
        )?;
        Ok(())
    }

    /// Fetch credential metadata for a device.
    pub fn get_credential(&self, device_id: &DeviceId) -> Result<Option<StoredCredential>, StoreError> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT device_id, username, auth_method, vault_ref, sudo_password_stored
                 FROM credentials WHERE device_id = ?1",
                params![device_id.0.to_string()],
                |r| {
                    let dev_s: String = r.get(0)?;
                    let username: String = r.get(1)?;
                    let auth_s: String = r.get(2)?;
                    let vault_ref: String = r.get(3)?;
                    let sudo: i32 = r.get(4)?;
                    Ok((dev_s, username, auth_s, vault_ref, sudo))
                },
            )
            .optional()?;
        row.map(|(dev_s, username, auth_s, vault_ref, sudo)| {
            Ok(StoredCredential {
                device_id: parse_device_id(&dev_s)?,
                username,
                auth_method: str_to_auth(&auth_s)?,
                vault_ref,
                sudo_password_stored: sudo != 0,
            })
        })
        .transpose()
    }

    /// Save (or explicitly re-trust) a device's host-key fingerprint.
    pub fn trust_host_key(
        &self,
        device_id: &DeviceId,
        algorithm: &str,
        sha256_fingerprint: &str,
    ) -> Result<(), StoreError> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO host_keys (id, device_id, algorithm, sha256_fingerprint, first_seen)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(device_id, algorithm) DO UPDATE SET
               sha256_fingerprint = excluded.sha256_fingerprint,
               first_seen = excluded.first_seen",
            params![
                Uuid::new_v4().to_string(),
                device_id.0.to_string(),
                algorithm,
                sha256_fingerprint,
                now_rfc3339()
            ],
        )?;
        Ok(())
    }

    /// Return the trusted host key for a device (most recent / primary).
    pub fn get_host_key(&self, device_id: &DeviceId) -> Result<Option<StoredHostKey>, StoreError> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT device_id, algorithm, sha256_fingerprint, first_seen
                 FROM host_keys WHERE device_id = ?1 LIMIT 1",
                params![device_id.0.to_string()],
                |r| {
                    let dev_s: String = r.get(0)?;
                    let algorithm: String = r.get(1)?;
                    let sha256_fingerprint: String = r.get(2)?;
                    let first_seen: String = r.get(3)?;
                    Ok((dev_s, algorithm, sha256_fingerprint, first_seen))
                },
            )
            .optional()?;
        row.map(|(dev_s, algorithm, sha256_fingerprint, first_seen)| {
            Ok(StoredHostKey {
                device_id: parse_device_id(&dev_s)?,
                algorithm,
                sha256_fingerprint,
                first_seen,
            })
        })
        .transpose()
    }

    /// Append a redacted audit record.
    pub fn append_audit(
        &self,
        device_id: Option<&DeviceId>,
        action: &str,
        command: &str,
        exit_code: Option<i32>,
    ) -> Result<i64, StoreError> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO audit_events (device_id, action, command, exit_code, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![device_id.map(|d| d.0.to_string()), action, command, exit_code, now_rfc3339()],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// List recent audit records (newest first).
    pub fn list_audit(
        &self,
        device_id: Option<&DeviceId>,
        limit: usize,
    ) -> Result<Vec<AuditEntry>, StoreError> {
        let conn = self.lock()?;
        let limit = i64::try_from(limit.min(500)).unwrap_or(100);
        let mut out = Vec::new();
        if let Some(id) = device_id {
            let mut stmt = conn.prepare(
                "SELECT id, device_id, action, command, exit_code, created_at
                 FROM audit_events WHERE device_id = ?1 ORDER BY id DESC LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![id.0.to_string(), limit], row_to_audit)?;
            for r in rows {
                out.push(r?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, device_id, action, command, exit_code, created_at
                 FROM audit_events ORDER BY id DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit], row_to_audit)?;
            for r in rows {
                out.push(r?);
            }
        }
        Ok(out)
    }

    /// List saved AI agent profiles for `device_id`.
    pub fn list_agent_profiles(&self, device_id: &DeviceId) -> Result<Vec<AgentProfile>, StoreError> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, device_id, preset_id, name, transport, command, endpoint, model, via_ssh_tunnel, api_key_stored, is_default
             FROM agent_profiles WHERE device_id = ?1 ORDER BY is_default DESC, created_at ASC",
        )?;
        let rows = stmt.query_map(params![device_id.0.to_string()], row_to_agent_profile)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Insert or update an AI agent profile (API keys are stored only in `SecretVault`).
    pub fn upsert_agent_profile(&self, profile: &AgentProfile) -> Result<(), StoreError> {
        let device_id =
            profile.device_id.ok_or_else(|| StoreError::Corrupt("agent profile missing device_id".into()))?;
        let conn = self.lock()?;
        if profile.is_default {
            conn.execute(
                "UPDATE agent_profiles SET is_default = 0 WHERE device_id = ?1",
                params![device_id.0.to_string()],
            )?;
        }
        conn.execute(
            "INSERT INTO agent_profiles (id, device_id, preset_id, name, transport, command, endpoint, model, via_ssh_tunnel, api_key_stored, is_default, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(id) DO UPDATE SET
               preset_id = excluded.preset_id,
               name = excluded.name,
               transport = excluded.transport,
               command = excluded.command,
               endpoint = excluded.endpoint,
               model = excluded.model,
               via_ssh_tunnel = excluded.via_ssh_tunnel,
               api_key_stored = excluded.api_key_stored,
               is_default = excluded.is_default",
            params![
                profile.id,
                device_id.0.to_string(),
                profile.preset_id,
                profile.name,
                transport_to_str(profile.transport),
                profile.command,
                profile.endpoint,
                profile.model,
                i32::from(profile.via_ssh_tunnel),
                i32::from(profile.api_key_stored),
                i32::from(profile.is_default),
                now_rfc3339(),
            ],
        )?;
        Ok(())
    }

    /// Delete an AI agent profile for `device_id`.
    pub fn delete_agent_profile(&self, device_id: &DeviceId, profile_id: &str) -> Result<bool, StoreError> {
        let conn = self.lock()?;
        let n = conn.execute(
            "DELETE FROM agent_profiles WHERE id = ?1 AND device_id = ?2",
            params![profile_id, device_id.0.to_string()],
        )?;
        Ok(n > 0)
    }
}

fn transport_to_str(t: AgentTransportKind) -> &'static str {
    match t {
        AgentTransportKind::AcpStdio => "acp_stdio",
        AgentTransportKind::OpenAiHttp => "openai_http",
        AgentTransportKind::InteractiveCli => "interactive_cli",
    }
}

fn str_to_transport(s: &str) -> Result<AgentTransportKind, rusqlite::Error> {
    match s {
        "acp_stdio" => Ok(AgentTransportKind::AcpStdio),
        "openai_http" => Ok(AgentTransportKind::OpenAiHttp),
        "interactive_cli" => Ok(AgentTransportKind::InteractiveCli),
        other => Err(rusqlite::Error::FromSqlConversionFailure(
            4,
            rusqlite::types::Type::Text,
            Box::new(StoreError::Corrupt(format!("unknown agent transport `{other}`"))),
        )),
    }
}

fn row_to_agent_profile(r: &rusqlite::Row<'_>) -> rusqlite::Result<AgentProfile> {
    let dev_s: String = r.get(1)?;
    let device_id = Uuid::parse_str(&dev_s).map(DeviceId).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(1, rusqlite::types::Type::Text, Box::new(e))
    })?;
    let tr_s: String = r.get(4)?;
    Ok(AgentProfile {
        id: r.get(0)?,
        device_id: Some(device_id),
        preset_id: r.get(2)?,
        name: r.get(3)?,
        transport: str_to_transport(&tr_s)?,
        command: r.get(5)?,
        endpoint: r.get(6)?,
        model: r.get(7)?,
        via_ssh_tunnel: r.get::<_, i32>(8)? != 0,
        api_key_stored: r.get::<_, i32>(9)? != 0,
        is_default: r.get::<_, i32>(10)? != 0,
    })
}

/// Current UTC timestamp in RFC3339 format.
pub fn now_rfc3339() -> String {
    Timestamp::now().to_string()
}

fn parse_device_id(s: &str) -> Result<DeviceId, StoreError> {
    Uuid::parse_str(s).map(DeviceId).map_err(|e| StoreError::Corrupt(format!("bad device uuid `{s}`: {e}")))
}

fn row_to_device(r: &rusqlite::Row<'_>) -> rusqlite::Result<StoredDevice> {
    let id_s: String = r.get(0)?;
    let id = Uuid::parse_str(&id_s).map(DeviceId).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok(StoredDevice {
        id,
        name: r.get(1)?,
        board_id: r.get(2)?,
        os_release: r.get(3)?,
        arch: r.get(4)?,
        hostname: r.get(5)?,
        created_at: r.get(6)?,
        last_seen: r.get(7)?,
    })
}

fn row_to_audit(r: &rusqlite::Row<'_>) -> rusqlite::Result<AuditEntry> {
    let dev_s: Option<String> = r.get(1)?;
    let device_id = dev_s
        .map(|s| {
            Uuid::parse_str(&s).map(DeviceId).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(1, rusqlite::types::Type::Text, Box::new(e))
            })
        })
        .transpose()?;
    Ok(AuditEntry {
        id: r.get(0)?,
        device_id,
        action: r.get(2)?,
        command: r.get(3)?,
        exit_code: r.get(4)?,
        created_at: r.get(5)?,
    })
}

fn kind_to_str(k: EndpointKind) -> &'static str {
    match k {
        EndpointKind::Usb => "usb",
        EndpointKind::Lan => "lan",
        EndpointKind::Ap => "ap",
        EndpointKind::Remote => "remote",
    }
}

fn str_to_kind(s: &str) -> Result<EndpointKind, StoreError> {
    match s {
        "usb" => Ok(EndpointKind::Usb),
        "lan" => Ok(EndpointKind::Lan),
        "ap" => Ok(EndpointKind::Ap),
        "remote" => Ok(EndpointKind::Remote),
        other => Err(StoreError::Corrupt(format!("unknown endpoint kind `{other}`"))),
    }
}

fn auth_to_str(a: AuthMethod) -> &'static str {
    match a {
        AuthMethod::Key => "key",
        AuthMethod::Password => "password",
    }
}

fn str_to_auth(s: &str) -> Result<AuthMethod, StoreError> {
    match s {
        "key" => Ok(AuthMethod::Key),
        "password" => Ok(AuthMethod::Password),
        other => Err(StoreError::Corrupt(format!("unknown auth method `{other}`"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_endpoints_credentials_and_cascade() {
        let store = Store::open_in_memory().unwrap();
        let id = DeviceId(Uuid::new_v4());
        store
            .upsert_device(&StoredDevice {
                id,
                name: "RP Zero".into(),
                board_id: Some("pi-zero-2-w".into()),
                os_release: Some("Debian 13".into()),
                arch: Some("aarch64".into()),
                hostname: "RP".into(),
                created_at: now_rfc3339(),
                last_seen: None,
            })
            .unwrap();
        store
            .add_endpoint(
                &id,
                &Endpoint { kind: EndpointKind::Lan, host: "RP.local".into(), port: 22, priority: 20 },
            )
            .unwrap();
        store
            .add_endpoint(
                &id,
                &Endpoint { kind: EndpointKind::Usb, host: "10.55.0.1".into(), port: 22, priority: 10 },
            )
            .unwrap();
        store
            .set_credential(&StoredCredential {
                device_id: id,
                username: "aniket".into(),
                auth_method: AuthMethod::Key,
                vault_ref: format!("device/{}/ssh-key", id.0),
                sudo_password_stored: false,
            })
            .unwrap();
        store.trust_host_key(&id, "ssh-ed25519", "SHA256:abc123").unwrap();
        store.append_audit(Some(&id), "onboard", "added device RP", Some(0)).unwrap();

        let eps = store.list_endpoints(&id).unwrap();
        assert_eq!(eps.len(), 2);
        assert_eq!(eps[0].kind, EndpointKind::Usb);
        assert_eq!(eps[1].kind, EndpointKind::Lan);
        assert_eq!(store.find_device_by_name_or_id("rp").unwrap().unwrap().id, id);
        assert_eq!(store.get_host_key(&id).unwrap().unwrap().sha256_fingerprint, "SHA256:abc123");
        assert_eq!(store.list_audit(Some(&id), 10).unwrap().len(), 1);

        assert!(store.delete_device(&id).unwrap());
        assert!(store.list_endpoints(&id).unwrap().is_empty());
        assert!(store.get_credential(&id).unwrap().is_none());
        assert!(store.get_host_key(&id).unwrap().is_none());
        // Audit history survives with device_id set to NULL
        assert_eq!(store.list_audit(None, 10).unwrap().len(), 1);
        assert!(store.list_audit(None, 10).unwrap()[0].device_id.is_none());
    }

    #[test]
    fn schema_has_no_secret_columns() {
        let store = Store::open_in_memory().unwrap();
        let conn = store.lock().unwrap();
        let mut stmt = conn.prepare("PRAGMA table_info(credentials)").unwrap();
        let cols: Vec<String> = stmt.query_map([], |r| r.get(1)).unwrap().map(Result::unwrap).collect();
        assert!(!cols.iter().any(|c| c.contains("password_value") || c.contains("private_key")));
        assert!(cols.contains(&"vault_ref".to_owned()));

        let mut ap_stmt = conn.prepare("PRAGMA table_info(agent_profiles)").unwrap();
        let ap_cols: Vec<String> = ap_stmt.query_map([], |r| r.get(1)).unwrap().map(Result::unwrap).collect();
        assert!(!ap_cols.iter().any(|c| c == "api_key" || c == "secret" || c == "token"));
        assert!(ap_cols.contains(&"api_key_stored".to_owned()));
    }

    #[test]
    fn agent_profile_crud_and_cascade() {
        let store = Store::open_in_memory().unwrap();
        let id = DeviceId(Uuid::new_v4());
        store
            .upsert_device(&StoredDevice {
                id,
                name: "RP Zero".into(),
                board_id: Some("pi-zero-2-w".into()),
                os_release: None,
                arch: Some("aarch64".into()),
                hostname: "RP".into(),
                created_at: now_rfc3339(),
                last_seen: None,
            })
            .unwrap();
        store
            .upsert_agent_profile(&AgentProfile {
                id: "p1".into(),
                device_id: Some(id),
                preset_id: "zeroclaw".into(),
                name: "ZeroClaw".into(),
                transport: AgentTransportKind::AcpStdio,
                command: Some("~/.cargo/bin/zeroclaw acp".into()),
                endpoint: None,
                model: None,
                via_ssh_tunnel: false,
                api_key_stored: false,
                is_default: true,
            })
            .unwrap();
        let list = store.list_agent_profiles(&id).unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].is_default);
        assert_eq!(list[0].preset_id, "zeroclaw");
        assert!(store.delete_agent_profile(&id, "p1").unwrap());
        assert!(store.list_agent_profiles(&id).unwrap().is_empty());
    }
}
