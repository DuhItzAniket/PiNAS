//! High-level PiNAS facade composing store, secret vault, discovery, SSH pool, and catalogs.

use crate::Catalog;
use crate::inventory::{INVENTORY_SCRIPT, parse_inventory_json};
use crate::redact::SecretRedactor;
use crate::session_pool::{ConnectParams, SessionPool, map_ssh_err};
use pinas_discovery::{DiscoverOptions, discover};
use pinas_protocol::{
    AddDeviceRequest, AuditEntry, AuthMethod, DeviceId, DeviceInventory, DeviceSummary, DiscoveredCandidate,
    Endpoint, ErrorInfo, ErrorKind, ExecOutput, ProbeHostResult,
};
use pinas_ssh::{
    Auth, HostKeyPolicy, PtyShell, SshSession, SshTarget, generate_ed25519_keypair, probe_host_key,
};
use pinas_store::{
    SecretRef, SecretVault, Store, StoreError, StoredCredential, StoredDevice, default_vault, now_rfc3339,
};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;
use zeroize::Zeroizing;

/// Central application engine shared by `pinas-cli` and `apps/pinas-app`.
pub struct PiNasCore {
    store: Store,
    vault: Arc<dyn SecretVault>,
    pool: SessionPool,
    catalog: Catalog,
    redactor: SecretRedactor,
}

impl PiNasCore {
    /// Open the default OS-appropriate SQLite store and secret vault.
    pub fn open_default() -> Result<Self, ErrorInfo> {
        let store = Store::open_default().map_err(map_store_err)?;
        let vault = default_vault();
        Ok(Self::with_store_and_vault(store, vault))
    }

    /// Construct with explicit store and vault (used for tests and `--ephemeral` CLI mode).
    pub fn with_store_and_vault(store: Store, vault: Arc<dyn SecretVault>) -> Self {
        Self {
            store,
            vault,
            pool: SessionPool::default(),
            catalog: Catalog::builtin(),
            redactor: SecretRedactor::default(),
        }
    }

    /// Embedded board and recipe catalog.
    pub fn catalog(&self) -> Catalog {
        self.catalog
    }

    /// Access the underlying SQLite store.
    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Discover reachable Raspberry Pi SSH candidates (USB, mDNS, hostname, optional subnet).
    pub async fn discover_devices(&self, opts: DiscoverOptions) -> Vec<DiscoveredCandidate> {
        discover(opts).await
    }

    /// Probe an SSH host's identity key fingerprint (TOFU).
    pub async fn probe_host(&self, host: &str, port: u16) -> Result<ProbeHostResult, ErrorInfo> {
        probe_host_key(host.trim(), port, Duration::from_secs(6)).await.map_err(map_ssh_err)
    }

    /// List all saved devices with their live connection states and endpoints.
    pub fn list_devices(&self) -> Result<Vec<DeviceSummary>, ErrorInfo> {
        let devices = self.store.list_devices().map_err(map_store_err)?;
        let mut out = Vec::with_capacity(devices.len());
        for d in devices {
            out.push(self.to_summary(&d)?);
        }
        Ok(out)
    }

    /// Look up one saved device by UUID or name/hostname.
    pub fn resolve_device(&self, id_or_name: &str) -> Result<DeviceSummary, ErrorInfo> {
        let d =
            self.store.find_device_by_name_or_id(id_or_name).map_err(map_store_err)?.ok_or_else(|| {
                ErrorInfo::new(
                    ErrorKind::InvalidInput,
                    format!("Device `{id_or_name}` not found."),
                    Some("Check saved devices or add this Pi first."),
                )
            })?;
        self.to_summary(&d)
    }

    /// Look up one saved device by [`DeviceId`].
    pub fn get_device(&self, id: &DeviceId) -> Result<DeviceSummary, ErrorInfo> {
        let d = self
            .store
            .get_device(id)
            .map_err(map_store_err)?
            .ok_or_else(|| ErrorInfo::new(ErrorKind::InvalidInput, "Device not found.", None))?;
        self.to_summary(&d)
    }

    fn to_summary(&self, d: &StoredDevice) -> Result<DeviceSummary, ErrorInfo> {
        let endpoints = self.store.list_endpoints(&d.id).map_err(map_store_err)?;
        let cred = self.store.get_credential(&d.id).map_err(map_store_err)?;
        let host_key = self.store.get_host_key(&d.id).map_err(map_store_err)?;
        let board_name =
            d.board_id.as_deref().and_then(|id| self.catalog.boards().get(id)).map(|b| b.name.clone());
        Ok(DeviceSummary {
            id: d.id,
            name: d.name.clone(),
            board_id: d.board_id.clone(),
            board_name,
            hostname: d.hostname.clone(),
            os: d.os_release.clone(),
            state: self.pool.state(&d.id),
            endpoints,
            demo: false,
            username: cred.as_ref().map(|c| c.username.clone()).unwrap_or_default(),
            last_seen: d.last_seen.clone(),
            host_key: host_key.map(|k| k.sha256_fingerprint),
            sudo_saved: cred.is_some_and(|c| c.sudo_password_stored),
        })
    }

    /// Onboard a new Raspberry Pi:
    /// 1. Connect using password & verify host key (TOFU).
    /// 2. Generate per-device Ed25519 keypair, install pubkey, verify key-based login.
    /// 3. Store secrets strictly in `SecretVault` (never SQLite).
    /// 4. Collect initial hardware/OS inventory and persist the device.
    pub async fn onboard_device(&self, req: AddDeviceRequest) -> Result<DeviceSummary, ErrorInfo> {
        if req.host.trim().is_empty() || req.username.trim().is_empty() {
            return Err(ErrorInfo::new(ErrorKind::InvalidInput, "Host and username are required.", None));
        }
        let password = req.password.as_deref().filter(|p| !p.is_empty()).ok_or_else(|| {
            ErrorInfo::new(
                ErrorKind::InvalidInput,
                "A login password is required to onboard a Pi.",
                Some("PiNAS swaps your password for a secure per-device SSH key automatically."),
            )
        })?;
        self.redactor.register(password);

        let ep = Endpoint {
            kind: req.endpoint_kind,
            host: req.host.trim().to_owned(),
            port: req.port,
            priority: default_priority(req.endpoint_kind),
        };
        let target = SshTarget { endpoint: ep.clone(), username: req.username.trim().to_owned() };
        let policy = match req.expected_host_key.as_deref().filter(|s| !s.is_empty()) {
            Some(fp) => HostKeyPolicy::ExpectFingerprint(fp.to_owned()),
            None => HostKeyPolicy::ProbeOnly,
        };
        let timeout = Duration::from_secs(10);

        // 1. Connect with password & verify host key.
        let (pw_sess, probe) = SshSession::connect(
            &target,
            &Auth::Password(Zeroizing::new(password.to_owned())),
            policy,
            timeout,
        )
        .await
        .map_err(map_ssh_err)?;

        let device_id = DeviceId(Uuid::new_v4());
        let key_comment = format!("pinas-{}", device_id.0);

        // 2. Generate per-device Ed25519 keypair, install to ~/.ssh/authorized_keys, verify key login.
        let kp = generate_ed25519_keypair(&key_comment).map_err(map_ssh_err)?;
        self.redactor.register(&kp.private_pem);
        if let Err(err) = pw_sess.install_public_key(&kp.public_openssh).await {
            pw_sess.close().await;
            return Err(map_ssh_err(err));
        }
        pw_sess.close().await;

        let key_auth = Auth::PrivateKeyPem(kp.private_pem.clone());
        let (key_sess, _) = SshSession::connect(
            &target,
            &key_auth,
            HostKeyPolicy::ExpectFingerprint(probe.sha256.clone()),
            timeout,
        )
        .await
        .map_err(map_ssh_err)?;
        let key_sess = Arc::new(key_sess);

        // 3. Collect live inventory over the verified key session.
        let inv_res = key_sess.exec(INVENTORY_SCRIPT, Duration::from_secs(15)).await;
        let inv = inv_res
            .ok()
            .filter(|o| o.exit_code == 0)
            .and_then(|o| parse_inventory_json(&o.stdout, self.catalog.boards()).ok());

        // 4. Persist private key (and optional sudo password) in vault, metadata in SQLite.
        let key_ref = SecretRef::for_device(&device_id, "ssh-key");
        self.vault.set(&key_ref, kp.private_pem.as_bytes()).map_err(|e| {
            ErrorInfo::new(ErrorKind::Internal, format!("Could not store SSH key in OS vault: {e}"), None)
        })?;
        let mut sudo_stored = false;
        if req.save_sudo_password {
            let sudo_ref = SecretRef::for_device(&device_id, "sudo-pw");
            self.vault.set(&sudo_ref, password.as_bytes()).map_err(|e| {
                ErrorInfo::new(
                    ErrorKind::Internal,
                    format!("Could not store sudo password in OS vault: {e}"),
                    None,
                )
            })?;
            sudo_stored = true;
        }

        let display_name = if req.name.trim().is_empty() {
            inv.as_ref().map(|i| i.hostname.clone()).unwrap_or_else(|| ep.host.clone())
        } else {
            req.name.trim().to_owned()
        };
        let board_id = inv.as_ref().and_then(|i| i.board_id.clone()).or(req.board_id);

        let stored = StoredDevice {
            id: device_id,
            name: display_name,
            board_id,
            os_release: inv.as_ref().and_then(|i| i.os_pretty.clone()),
            arch: inv.as_ref().and_then(|i| i.arch.map(|a| a.as_str().to_owned())),
            hostname: inv.as_ref().map(|i| i.hostname.clone()).unwrap_or_else(|| ep.host.clone()),
            created_at: now_rfc3339(),
            last_seen: Some(now_rfc3339()),
        };

        self.store.upsert_device(&stored).map_err(map_store_err)?;
        self.store.add_endpoint(&device_id, &ep).map_err(map_store_err)?;
        self.store.mark_endpoint_ok(&device_id, &ep).map_err(map_store_err)?;
        self.store
            .set_credential(&StoredCredential {
                device_id,
                username: target.username,
                auth_method: AuthMethod::Key,
                vault_ref: key_ref.0,
                sudo_password_stored: sudo_stored,
            })
            .map_err(map_store_err)?;
        self.store.trust_host_key(&device_id, &probe.algorithm, &probe.sha256).map_err(map_store_err)?;
        self.audit(Some(&device_id), "onboard", &format!("onboarded {}:{}", ep.host, ep.port), Some(0));

        self.pool.insert_active(&device_id, key_sess, ep).await;
        self.get_device(&device_id)
    }

    /// Delete a device and scrub its secrets from the vault.
    pub async fn delete_device(&self, id: &DeviceId) -> Result<bool, ErrorInfo> {
        self.pool.disconnect(id).await;
        let _ = self.vault.delete(&SecretRef::for_device(id, "ssh-key"));
        let _ = self.vault.delete(&SecretRef::for_device(id, "sudo-pw"));
        let deleted = self.store.delete_device(id).map_err(map_store_err)?;
        if deleted {
            self.audit(None, "delete_device", &format!("deleted device {}", id.0), Some(0));
        }
        Ok(deleted)
    }

    /// Add an endpoint (e.g. USB `10.55.0.1` alongside LAN `RP`) to an existing device.
    pub fn add_endpoint(&self, id: &DeviceId, ep: Endpoint) -> Result<DeviceSummary, ErrorInfo> {
        self.store.add_endpoint(id, &ep).map_err(map_store_err)?;
        self.audit(
            Some(id),
            "add_endpoint",
            &format!("added {:?} {}:{}", ep.kind, ep.host, ep.port),
            Some(0),
        );
        self.get_device(id)
    }

    /// Connect to a saved device (trying its endpoints in priority order).
    pub async fn connect_device(&self, id: &DeviceId) -> Result<DeviceSummary, ErrorInfo> {
        let (cred, eps, fp, auth) = self.load_conn_context(id)?;
        let params = ConnectParams {
            username: &cred.username,
            endpoints: &eps,
            auth: &auth,
            expected_host_key: fp.as_deref(),
        };
        let (_, ep, _, _) = self.pool.connect_endpoints(id, &params, Duration::from_secs(6)).await?;
        let _ = self.store.mark_endpoint_ok(id, &ep);
        let _ = self.store.touch_last_seen(id);
        self.audit(Some(id), "connect", &format!("connected via {}:{}", ep.host, ep.port), Some(0));
        self.get_device(id)
    }

    /// Disconnect an active session for `id`.
    pub async fn disconnect_device(&self, id: &DeviceId) -> Result<DeviceSummary, ErrorInfo> {
        self.pool.disconnect(id).await;
        self.get_device(id)
    }

    /// Run a non-privileged command with automatic multi-endpoint failover.
    pub async fn exec(&self, id: &DeviceId, cmd: &str) -> Result<ExecOutput, ErrorInfo> {
        let (cred, eps, fp, auth) = self.load_conn_context(id)?;
        let params = ConnectParams {
            username: &cred.username,
            endpoints: &eps,
            auth: &auth,
            expected_host_key: fp.as_deref(),
        };
        let res = self.pool.exec_with_failover(id, &params, cmd, Duration::from_secs(30)).await;

        match res {
            Ok((mut out, ep)) => {
                out.stdout = self.redactor.scrub(&out.stdout);
                out.stderr = self.redactor.scrub(&out.stderr);
                let _ = self.store.mark_endpoint_ok(id, &ep);
                let _ = self.store.touch_last_seen(id);
                self.audit(Some(id), "exec", cmd, Some(out.exit_code));
                Ok(out)
            }
            Err(e) => {
                self.audit(Some(id), "exec", cmd, None);
                Err(e)
            }
        }
    }

    /// Run a script as `root` via SFTP upload + `sudo -S` without a PTY.
    pub async fn exec_sudo(
        &self,
        id: &DeviceId,
        script: &str,
        sudo_password_override: Option<&str>,
    ) -> Result<ExecOutput, ErrorInfo> {
        let (cred, eps, fp, auth) = self.load_conn_context(id)?;
        let pw: Option<Zeroizing<String>> = if let Some(p) = sudo_password_override {
            self.redactor.register(p);
            Some(Zeroizing::new(p.to_owned()))
        } else {
            self.load_sudo_password(id)?
        };

        let params = ConnectParams {
            username: &cred.username,
            endpoints: &eps,
            auth: &auth,
            expected_host_key: fp.as_deref(),
        };
        let (sess, ep, _, _) = self.pool.connect_endpoints(id, &params, Duration::from_secs(6)).await?;

        let mut out = sess
            .exec_sudo(script, pw.as_deref().map(String::as_str), Duration::from_secs(60))
            .await
            .map_err(map_ssh_err)?;
        out.stdout = self.redactor.scrub(&out.stdout);
        out.stderr = self.redactor.scrub(&out.stderr);
        let _ = self.store.mark_endpoint_ok(id, &ep);
        let _ = self.store.touch_last_seen(id);
        let preview = script.lines().next().unwrap_or("<script>");
        self.audit(Some(id), "exec_sudo", preview, Some(out.exit_code));
        Ok(out)
    }

    /// Collect live hardware & OS inventory from `id` and update its saved profile.
    pub async fn collect_inventory(&self, id: &DeviceId) -> Result<DeviceInventory, ErrorInfo> {
        let out = self.exec(id, INVENTORY_SCRIPT).await?;
        if out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("Inventory script failed (exit {}): {}", out.exit_code, out.stderr.trim()),
                None,
            ));
        }
        let inv = parse_inventory_json(&out.stdout, self.catalog.boards()).map_err(|e| {
            ErrorInfo::new(ErrorKind::Internal, format!("Could not parse device inventory: {e}"), None)
        })?;
        self.store.update_device_inventory(id, &inv).map_err(map_store_err)?;
        Ok(inv)
    }

    /// Open a PTY shell session for `id` and return `(session_id, Arc<PtyShell>)`.
    pub async fn open_terminal(
        &self,
        id: &DeviceId,
        cols: u32,
        rows: u32,
    ) -> Result<(String, Arc<PtyShell>), ErrorInfo> {
        let (cred, eps, fp, auth) = self.load_conn_context(id)?;
        let params = ConnectParams {
            username: &cred.username,
            endpoints: &eps,
            auth: &auth,
            expected_host_key: fp.as_deref(),
        };
        let (sess, ep, _, _) = self.pool.connect_endpoints(id, &params, Duration::from_secs(6)).await?;
        let shell = Arc::new(sess.open_pty_shell(cols, rows).await.map_err(map_ssh_err)?);
        let sid = self.pool.register_shell(*id, Arc::clone(&shell)).await;
        let _ = self.store.mark_endpoint_ok(id, &ep);
        let _ = self.store.touch_last_seen(id);
        self.audit(Some(id), "terminal_open", &format!("opened PTY ({cols}x{rows})"), Some(0));
        Ok((sid, shell))
    }

    /// Write bytes to an open PTY terminal session.
    pub async fn terminal_write(&self, session_id: &str, data: &[u8]) -> Result<(), ErrorInfo> {
        let shell =
            self.pool.get_shell(session_id).await.ok_or_else(|| {
                ErrorInfo::new(ErrorKind::InvalidInput, "Terminal session is closed.", None)
            })?;
        shell.write(data).await.map_err(map_ssh_err)
    }

    /// Resize an open PTY terminal session.
    pub async fn terminal_resize(&self, session_id: &str, cols: u32, rows: u32) -> Result<(), ErrorInfo> {
        let shell =
            self.pool.get_shell(session_id).await.ok_or_else(|| {
                ErrorInfo::new(ErrorKind::InvalidInput, "Terminal session is closed.", None)
            })?;
        shell.resize(cols, rows).await.map_err(map_ssh_err)
    }

    /// Close an open PTY terminal session.
    pub async fn terminal_close(&self, session_id: &str) -> Result<(), ErrorInfo> {
        self.pool.remove_shell(session_id).await;
        Ok(())
    }

    /// List redacted audit entries (newest first).
    pub fn list_audit(
        &self,
        device_id: Option<&DeviceId>,
        limit: usize,
    ) -> Result<Vec<AuditEntry>, ErrorInfo> {
        self.store.list_audit(device_id, limit).map_err(map_store_err)
    }

    fn load_conn_context(
        &self,
        id: &DeviceId,
    ) -> Result<(StoredCredential, Vec<Endpoint>, Option<String>, Auth), ErrorInfo> {
        let cred = self.store.get_credential(id).map_err(map_store_err)?.ok_or_else(|| {
            ErrorInfo::new(ErrorKind::InvalidInput, "No credentials stored for device.", None)
        })?;
        let eps = self.store.list_endpoints(id).map_err(map_store_err)?;
        let fp = self.store.get_host_key(id).map_err(map_store_err)?.map(|h| h.sha256_fingerprint);
        let secret_bytes = self
            .vault
            .get(&SecretRef(cred.vault_ref.clone()))
            .map_err(|e| ErrorInfo::new(ErrorKind::Internal, format!("Vault error: {e}"), None))?
            .ok_or_else(|| {
                ErrorInfo::new(
                    ErrorKind::AuthFailed,
                    "SSH key or password missing from OS vault.",
                    Some("Re-onboard the device or re-enter credentials."),
                )
            })?;
        let secret_str = Zeroizing::new(
            String::from_utf8(secret_bytes)
                .map_err(|_| ErrorInfo::new(ErrorKind::Internal, "Corrupt UTF-8 secret in vault.", None))?,
        );
        self.redactor.register(&secret_str);
        let auth = match cred.auth_method {
            AuthMethod::Key => Auth::PrivateKeyPem(secret_str),
            AuthMethod::Password => Auth::Password(secret_str),
        };
        Ok((cred, eps, fp, auth))
    }

    fn load_sudo_password(&self, id: &DeviceId) -> Result<Option<Zeroizing<String>>, ErrorInfo> {
        let Some(bytes) = self
            .vault
            .get(&SecretRef::for_device(id, "sudo-pw"))
            .map_err(|e| ErrorInfo::new(ErrorKind::Internal, format!("Vault error: {e}"), None))?
        else {
            return Ok(None);
        };
        let pw = Zeroizing::new(
            String::from_utf8(bytes)
                .map_err(|_| ErrorInfo::new(ErrorKind::Internal, "Corrupt sudo password in vault.", None))?,
        );
        self.redactor.register(&pw);
        Ok(Some(pw))
    }

    fn audit(&self, device_id: Option<&DeviceId>, action: &str, command: &str, exit_code: Option<i32>) {
        let clean = self.redactor.scrub(command);
        let _ = self.store.append_audit(device_id, action, &clean, exit_code);
    }
}

fn default_priority(kind: pinas_protocol::EndpointKind) -> i32 {
    match kind {
        pinas_protocol::EndpointKind::Usb => 10,
        pinas_protocol::EndpointKind::Lan => 20,
        pinas_protocol::EndpointKind::Ap => 30,
        pinas_protocol::EndpointKind::Remote => 40,
    }
}

fn map_store_err(e: StoreError) -> ErrorInfo {
    ErrorInfo::new(ErrorKind::Internal, e.to_string(), None)
}
