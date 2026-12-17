//! Multi-endpoint SSH session pool with automatic failover.

use pinas_protocol::{ConnectionState, DeviceId, Endpoint, ErrorInfo, ErrorKind, ExecOutput};
use pinas_ssh::{Auth, HostKeyPolicy, PtyShell, SshError, SshSession, SshTarget};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::sync::Mutex;

#[derive(Clone)]
struct ActiveEntry {
    session: Arc<SshSession>,
    endpoint: Endpoint,
}

/// Connection details passed to [`SessionPool::connect_endpoints`] and [`SessionPool::exec_with_failover`].
pub struct ConnectParams<'a> {
    /// SSH login username.
    pub username: &'a str,
    /// Candidate endpoints (sorted by priority inside [`SessionPool`]).
    pub endpoints: &'a [Endpoint],
    /// Authentication credential.
    pub auth: &'a Auth,
    /// Trusted SHA256 host-key fingerprint (`None` skips pinning).
    pub expected_host_key: Option<&'a str>,
}

/// Manages active SSH sessions, connection states, and PTY shells per device.
#[derive(Default)]
pub struct SessionPool {
    sessions: Mutex<HashMap<DeviceId, ActiveEntry>>,
    states: RwLock<HashMap<DeviceId, ConnectionState>>,
    shells: Mutex<HashMap<String, (DeviceId, Arc<PtyShell>)>>,
}

impl SessionPool {
    /// Current connection state for `device_id`.
    pub fn state(&self, device_id: &DeviceId) -> ConnectionState {
        self.states.read().ok().and_then(|g| g.get(device_id).cloned()).unwrap_or(ConnectionState::Idle)
    }

    fn set_state(&self, device_id: &DeviceId, state: ConnectionState) {
        if let Ok(mut g) = self.states.write() {
            g.insert(*device_id, state);
        }
    }

    /// Connect to `device_id` by trying `endpoints` in priority order.
    ///
    /// - Enforces `expected_host_key` (hard stop with [`ConnectionState::HostKeyMismatch`]).
    /// - Hard-stops on [`SshError::AuthFailed`].
    /// - Continues to the next endpoint on `Unreachable` / `Timeout`.
    pub async fn connect_endpoints(
        &self,
        device_id: &DeviceId,
        params: &ConnectParams<'_>,
        timeout: Duration,
    ) -> Result<(Arc<SshSession>, Endpoint, String, String), ErrorInfo> {
        if params.endpoints.is_empty() {
            self.set_state(device_id, ConnectionState::Unreachable);
            return Err(ErrorInfo::new(
                ErrorKind::Unreachable,
                "This device has no configured endpoints.",
                Some("Add a Wi-Fi, USB, or hotspot address."),
            ));
        }

        if let Some(existing) = self.active_if_alive(device_id).await {
            let fp = params.expected_host_key.unwrap_or_default().to_owned();
            return Ok((existing.session, existing.endpoint, "trusted".into(), fp));
        }

        let mut sorted = params.endpoints.to_vec();
        sorted.sort_by_key(|e| (e.priority, e.host.clone()));
        let policy = match params.expected_host_key {
            Some(fp) => HostKeyPolicy::ExpectFingerprint(fp.to_owned()),
            None => HostKeyPolicy::TrustAny,
        };

        self.set_state(device_id, ConnectionState::Probing);
        let mut last_err: Option<SshError> = None;

        for ep in sorted {
            self.set_state(device_id, ConnectionState::Authenticating);
            let target = SshTarget { endpoint: ep.clone(), username: params.username.to_owned() };
            match SshSession::connect(&target, params.auth, policy.clone(), timeout).await {
                Ok((sess, probe)) => {
                    let sess = Arc::new(sess);
                    {
                        let mut g = self.sessions.lock().await;
                        g.insert(
                            *device_id,
                            ActiveEntry { session: Arc::clone(&sess), endpoint: ep.clone() },
                        );
                    }
                    self.set_state(device_id, ConnectionState::Connected { endpoint: ep.clone() });
                    return Ok((sess, ep, probe.algorithm, probe.sha256));
                }
                Err(SshError::HostKeyMismatch { expected, presented }) => {
                    self.set_state(
                        device_id,
                        ConnectionState::HostKeyMismatch { presented: presented.clone() },
                    );
                    return Err(ErrorInfo::new(
                        ErrorKind::HostKeyMismatch,
                        format!("The Pi's identity key changed! Expected {expected}, got {presented}."),
                        Some("Verify the Pi wasn't replaced or reflashed before trusting the new key."),
                    ));
                }
                Err(SshError::AuthFailed) => {
                    self.set_state(device_id, ConnectionState::AuthFailed);
                    return Err(ErrorInfo::new(
                        ErrorKind::AuthFailed,
                        "SSH login was rejected.",
                        Some("Check the username, SSH key, or password for this device."),
                    ));
                }
                Err(err) => {
                    tracing::debug!(host = %ep.host, port = ep.port, error = %err, "endpoint unreachable, trying next");
                    last_err = Some(err);
                }
            }
        }

        self.set_state(device_id, ConnectionState::Unreachable);
        let msg = last_err
            .map(|e| format!("Could not reach the Pi on any configured address ({e})."))
            .unwrap_or_else(|| "Could not reach the Pi on any configured address.".into());
        Err(ErrorInfo::new(
            ErrorKind::Unreachable,
            msg,
            Some("Make sure the Pi is powered on and connected via Wi-Fi, USB cable, or hotspot."),
        ))
    }

    async fn active_if_alive(&self, device_id: &DeviceId) -> Option<ActiveEntry> {
        let mut g = self.sessions.lock().await;
        if let Some(entry) = g.get(device_id) {
            if entry.session.is_alive() {
                return Some(entry.clone());
            }
            g.remove(device_id);
        }
        None
    }

    /// Insert an already-established session (used after initial onboarding).
    pub async fn insert_active(&self, device_id: &DeviceId, session: Arc<SshSession>, endpoint: Endpoint) {
        self.sessions.lock().await.insert(*device_id, ActiveEntry { session, endpoint: endpoint.clone() });
        self.set_state(device_id, ConnectionState::Connected { endpoint });
    }

    /// Close and remove any active session and terminals for `device_id`.
    pub async fn disconnect(&self, device_id: &DeviceId) {
        let entry = self.sessions.lock().await.remove(device_id);
        if let Some(e) = entry {
            e.session.close().await;
        }
        let sids: Vec<String> = {
            let g = self.shells.lock().await;
            g.iter().filter(|(_, (d, _))| d == device_id).map(|(id, _)| id.clone()).collect()
        };
        for sid in sids {
            let _ = self.remove_shell(&sid).await;
        }
        self.set_state(device_id, ConnectionState::Idle);
    }

    /// Execute `cmd`, reconnecting / failing over to another endpoint if the current session died.
    pub async fn exec_with_failover(
        &self,
        device_id: &DeviceId,
        params: &ConnectParams<'_>,
        cmd: &str,
        cmd_timeout: Duration,
    ) -> Result<(ExecOutput, Endpoint), ErrorInfo> {
        let connect_timeout = Duration::from_secs(6);
        let (sess, ep, _, _) = self.connect_endpoints(device_id, params, connect_timeout).await?;

        match sess.exec(cmd, cmd_timeout).await {
            Ok(out) => Ok((out, ep)),
            Err(SshError::Channel(_)) | Err(SshError::Protocol(_)) | Err(SshError::Unreachable { .. }) => {
                // Drop dead session and attempt failover once on remaining endpoints.
                self.sessions.lock().await.remove(device_id);
                self.set_state(device_id, ConnectionState::Reconnecting);
                let (sess2, ep2, _, _) = self.connect_endpoints(device_id, params, connect_timeout).await?;
                let out = sess2.exec(cmd, cmd_timeout).await.map_err(map_ssh_err)?;
                Ok((out, ep2))
            }
            Err(e) => Err(map_ssh_err(e)),
        }
    }

    /// Register a newly opened [`PtyShell`] and return its unique session id.
    pub async fn register_shell(&self, device_id: DeviceId, shell: Arc<PtyShell>) -> String {
        let sid = uuid::Uuid::new_v4().to_string();
        self.shells.lock().await.insert(sid.clone(), (device_id, shell));
        sid
    }

    /// Look up an active [`PtyShell`] by session id.
    pub async fn get_shell(&self, session_id: &str) -> Option<Arc<PtyShell>> {
        self.shells.lock().await.get(session_id).map(|(_, s)| Arc::clone(s))
    }

    /// Remove and close an active [`PtyShell`].
    pub async fn remove_shell(&self, session_id: &str) -> Option<Arc<PtyShell>> {
        let removed = self.shells.lock().await.remove(session_id).map(|(_, s)| s);
        if let Some(ref s) = removed {
            let _ = s.close().await;
        }
        removed
    }
}

/// Convert an [`SshError`] into a user-presentable [`ErrorInfo`].
pub fn map_ssh_err(e: SshError) -> ErrorInfo {
    match e {
        SshError::Unreachable { .. } => ErrorInfo::new(
            ErrorKind::Unreachable,
            e.to_string(),
            Some("Check that the Pi is powered on and reachable over Wi-Fi, USB, or hotspot."),
        ),
        SshError::Timeout(_) => ErrorInfo::new(
            ErrorKind::Timeout,
            e.to_string(),
            Some("The Pi took too long to respond. Retry or check your connection."),
        ),
        SshError::HostKeyMismatch { .. } => ErrorInfo::new(
            ErrorKind::HostKeyMismatch,
            e.to_string(),
            Some("Verify the Pi wasn't replaced or reflashed before re-trusting."),
        ),
        SshError::AuthFailed => ErrorInfo::new(
            ErrorKind::AuthFailed,
            e.to_string(),
            Some("Verify your username, password, or SSH key."),
        ),
        SshError::KeyError(_) => ErrorInfo::new(ErrorKind::InvalidInput, e.to_string(), None),
        SshError::Channel(_) | SshError::Sftp(_) => {
            ErrorInfo::new(ErrorKind::CommandFailed, e.to_string(), None)
        }
        SshError::Protocol(_) => ErrorInfo::new(ErrorKind::Internal, e.to_string(), None),
    }
}
