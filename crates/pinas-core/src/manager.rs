//! High-level PiNAS facade composing store, secret vault, discovery, SSH pool, and catalogs.

use crate::Catalog;
use crate::control::{
    MAX_FILE_TRANSFER_BYTES, MAX_TEXT_PREVIEW_BYTES, TELEMETRY_SCRIPT, build_journalctl_command,
    parse_apt_search, parse_boot_toggles, parse_services_output, parse_telemetry_json,
    recommended_apps as builtin_recommended_apps, validate_backup_name, validate_hostname,
    validate_package_name, validate_timezone, validate_unit_name, validate_wifi_country,
};
use crate::inventory::{INVENTORY_SCRIPT, parse_inventory_json};
use crate::redact::SecretRedactor;
use crate::session_pool::{ConnectParams, SessionPool, map_ssh_err};
use pinas_discovery::{DiscoverOptions, discover};
use pinas_protocol::{
    AddDeviceRequest, AuditEntry, AuthMethod, BootConfig, DeviceId, DeviceInventory, DeviceSummary,
    DiscoveredCandidate, Endpoint, ErrorInfo, ErrorKind, ExecOutput, FileEntry, LogQuery, PackageSummary,
    PowerAction, ProbeHostResult, RecommendedApp, ServiceAction, ServiceInfo, SystemSettings,
    TelemetrySnapshot,
};
use pinas_ssh::{
    Auth, HostKeyPolicy, PtyShell, SshSession, SshTarget, generate_ed25519_keypair, probe_host_key,
    shell_quote,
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

    // ───────────────────────── Phase 2: Control ─────────────────────────

    async fn connected_session(&self, id: &DeviceId) -> Result<(Arc<SshSession>, Endpoint), ErrorInfo> {
        let (cred, eps, fp, auth) = self.load_conn_context(id)?;
        let params = ConnectParams {
            username: &cred.username,
            endpoints: &eps,
            auth: &auth,
            expected_host_key: fp.as_deref(),
        };
        let (sess, ep, _, _) = self.pool.connect_endpoints(id, &params, Duration::from_secs(6)).await?;
        let _ = self.store.mark_endpoint_ok(id, &ep);
        let _ = self.store.touch_last_seen(id);
        Ok((sess, ep))
    }

    /// Collect one live telemetry snapshot (CPU, temperature, throttling, RAM, disks, network).
    pub async fn get_telemetry(&self, id: &DeviceId) -> Result<TelemetrySnapshot, ErrorInfo> {
        let (cred, eps, fp, auth) = self.load_conn_context(id)?;
        let params = ConnectParams {
            username: &cred.username,
            endpoints: &eps,
            auth: &auth,
            expected_host_key: fp.as_deref(),
        };
        let (out, ep) =
            self.pool.exec_with_failover(id, &params, TELEMETRY_SCRIPT, Duration::from_secs(15)).await?;
        let _ = self.store.mark_endpoint_ok(id, &ep);
        let _ = self.store.touch_last_seen(id);
        if out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("Telemetry probe failed (exit {}): {}", out.exit_code, out.stderr.trim()),
                None,
            ));
        }
        parse_telemetry_json(&out.stdout, now_rfc3339()).map_err(|e| {
            ErrorInfo::new(ErrorKind::Internal, format!("Could not parse telemetry JSON: {e}"), None)
        })
    }

    /// List systemd service units on `id`.
    pub async fn list_services(&self, id: &DeviceId) -> Result<Vec<ServiceInfo>, ErrorInfo> {
        let out =
            self.exec(id, "systemctl list-units --type=service --all --no-pager --no-legend --plain").await?;
        if out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("Failed to list services (exit {}): {}", out.exit_code, out.stderr.trim()),
                None,
            ));
        }
        Ok(parse_services_output(&out.stdout))
    }

    /// Start, stop, restart, enable, or disable a systemd service unit.
    pub async fn control_service(
        &self,
        id: &DeviceId,
        unit: &str,
        action: ServiceAction,
    ) -> Result<ExecOutput, ErrorInfo> {
        let unit = unit.trim();
        validate_unit_name(unit)?;
        let script = format!("#!/bin/bash\nset -e\nsystemctl {} {}\n", action.as_str(), shell_quote(unit));
        let out = self.exec_sudo(id, &script, None).await?;
        self.audit(
            Some(id),
            "service",
            &format!("systemctl {} {unit}", action.as_str()),
            Some(out.exit_code),
        );
        if out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!(
                    "Could not {} `{unit}` (exit {}): {}",
                    action.as_str(),
                    out.exit_code,
                    out.stderr.trim()
                ),
                None,
            ));
        }
        Ok(out)
    }

    /// Curated recommended Debian packages.
    pub fn recommended_apps() -> Vec<RecommendedApp> {
        builtin_recommended_apps()
    }

    /// Search `apt` packages matching `query` and annotate installed versions.
    pub async fn apt_search(&self, id: &DeviceId, query: &str) -> Result<Vec<PackageSummary>, ErrorInfo> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let search_out = self.exec(id, &format!("apt-cache search -- {}", shell_quote(q))).await?;
        if search_out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("apt-cache search failed: {}", search_out.stderr.trim()),
                None,
            ));
        }
        let inst_out = self.exec(id, "dpkg-query -W -f='${Package}\\t${Version}\\n'").await?;
        Ok(parse_apt_search(&search_out.stdout, &inst_out.stdout, 50))
    }

    /// Run `apt-get update` as root.
    pub async fn apt_update(&self, id: &DeviceId) -> Result<ExecOutput, ErrorInfo> {
        let script =
            "#!/bin/bash\nset -e\nDEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=60 update\n";
        let out = self.exec_sudo(id, script, None).await?;
        self.audit(Some(id), "apt_update", "apt-get update", Some(out.exit_code));
        Ok(out)
    }

    /// Run `apt-get upgrade -y` as root.
    pub async fn apt_upgrade(&self, id: &DeviceId) -> Result<ExecOutput, ErrorInfo> {
        let script = "#!/bin/bash\nset -e\nDEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=60 upgrade -y\n";
        let out = self.exec_sudo(id, script, None).await?;
        self.audit(Some(id), "apt_upgrade", "apt-get upgrade -y", Some(out.exit_code));
        Ok(out)
    }

    /// Install a Debian package with `apt-get install -y`.
    pub async fn apt_install(&self, id: &DeviceId, package: &str) -> Result<ExecOutput, ErrorInfo> {
        let pkg = package.trim();
        validate_package_name(pkg)?;
        let script = format!(
            "#!/bin/bash\nset -e\nDEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=60 install -y {}\n",
            shell_quote(pkg)
        );
        let out = self.exec_sudo(id, &script, None).await?;
        self.audit(Some(id), "apt_install", &format!("apt-get install -y {pkg}"), Some(out.exit_code));
        Ok(out)
    }

    /// Remove a Debian package with `apt-get remove -y`.
    pub async fn apt_remove(&self, id: &DeviceId, package: &str) -> Result<ExecOutput, ErrorInfo> {
        let pkg = package.trim();
        validate_package_name(pkg)?;
        let script = format!(
            "#!/bin/bash\nset -e\nDEBIAN_FRONTEND=noninteractive apt-get -o DPkg::Lock::Timeout=60 remove -y {}\n",
            shell_quote(pkg)
        );
        let out = self.exec_sudo(id, &script, None).await?;
        self.audit(Some(id), "apt_remove", &format!("apt-get remove -y {pkg}"), Some(out.exit_code));
        Ok(out)
    }

    /// Schedule a clean reboot or shutdown 2 seconds out and drop the active SSH session.
    pub async fn power_action(&self, id: &DeviceId, action: PowerAction) -> Result<(), ErrorInfo> {
        let (verb, label) = match action {
            PowerAction::Reboot => ("reboot", "reboot"),
            PowerAction::Shutdown => ("poweroff", "shutdown"),
        };
        let script = format!("#!/bin/bash\nset -e\nsystemd-run --on-active=2 systemctl {verb}\n");
        let out = self.exec_sudo(id, &script, None).await?;
        self.audit(Some(id), "power", &format!("scheduled {label}"), Some(out.exit_code));
        if out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("Failed to schedule {label} (exit {}): {}", out.exit_code, out.stderr.trim()),
                None,
            ));
        }
        self.pool.disconnect(id).await;
        Ok(())
    }

    /// Poll until `id` reconnects over any configured endpoint or `timeout_secs` elapses.
    pub async fn wait_for_reconnect(
        &self,
        id: &DeviceId,
        timeout_secs: u64,
    ) -> Result<DeviceSummary, ErrorInfo> {
        let deadline = std::time::Instant::now() + Duration::from_secs(timeout_secs.clamp(5, 300));
        loop {
            match self.connect_device(id).await {
                Ok(dev) => return Ok(dev),
                Err(e) if matches!(e.kind, ErrorKind::HostKeyMismatch | ErrorKind::AuthFailed) => {
                    return Err(e);
                }
                Err(_) if std::time::Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_secs(3)).await;
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// List directory entries over SFTP.
    pub async fn files_list(&self, id: &DeviceId, path: &str) -> Result<Vec<FileEntry>, ErrorInfo> {
        let (sess, _) = self.connected_session(id).await?;
        sess.sftp_list_dir(path).await.map_err(map_ssh_err)
    }

    /// Create a directory over SFTP.
    pub async fn files_mkdir(&self, id: &DeviceId, path: &str) -> Result<(), ErrorInfo> {
        let (sess, _) = self.connected_session(id).await?;
        sess.sftp_mkdir(path).await.map_err(map_ssh_err)?;
        self.audit(Some(id), "files_mkdir", path, Some(0));
        Ok(())
    }

    /// Rename or move a file or directory over SFTP.
    pub async fn files_rename(&self, id: &DeviceId, old_path: &str, new_path: &str) -> Result<(), ErrorInfo> {
        let (sess, _) = self.connected_session(id).await?;
        sess.sftp_rename(old_path, new_path).await.map_err(map_ssh_err)?;
        self.audit(Some(id), "files_rename", &format!("{old_path} -> {new_path}"), Some(0));
        Ok(())
    }

    /// Delete a file or empty directory over SFTP.
    pub async fn files_delete(&self, id: &DeviceId, path: &str, is_dir: bool) -> Result<(), ErrorInfo> {
        let (sess, _) = self.connected_session(id).await?;
        sess.sftp_remove(path, is_dir).await.map_err(map_ssh_err)?;
        self.audit(Some(id), "files_delete", path, Some(0));
        Ok(())
    }

    /// Read a UTF-8 text file over SFTP (capped at [`MAX_TEXT_PREVIEW_BYTES`]).
    pub async fn files_read_text(&self, id: &DeviceId, path: &str) -> Result<String, ErrorInfo> {
        let (sess, _) = self.connected_session(id).await?;
        let bytes = sess.sftp_read_bytes(path, MAX_TEXT_PREVIEW_BYTES).await.map_err(map_ssh_err)?;
        String::from_utf8(bytes).map_err(|_| {
            ErrorInfo::new(
                ErrorKind::InvalidInput,
                "This file appears to be binary and cannot be edited as text.",
                Some("Download the file to inspect it locally."),
            )
        })
    }

    /// Write a UTF-8 text file over SFTP.
    pub async fn files_write_text(&self, id: &DeviceId, path: &str, content: &str) -> Result<(), ErrorInfo> {
        if content.len() > MAX_TEXT_PREVIEW_BYTES {
            return Err(ErrorInfo::new(
                ErrorKind::InvalidInput,
                format!("File exceeds the {MAX_TEXT_PREVIEW_BYTES}-byte text editor limit."),
                None,
            ));
        }
        let (sess, _) = self.connected_session(id).await?;
        sess.sftp_write_bytes(path, content.as_bytes()).await.map_err(map_ssh_err)?;
        self.audit(Some(id), "files_write", path, Some(0));
        Ok(())
    }

    /// Download a remote file over SFTP to `local_path` (capped at [`MAX_FILE_TRANSFER_BYTES`]).
    pub async fn files_download(
        &self,
        id: &DeviceId,
        remote_path: &str,
        local_path: &str,
    ) -> Result<u64, ErrorInfo> {
        let (sess, _) = self.connected_session(id).await?;
        let bytes = sess.sftp_read_bytes(remote_path, MAX_FILE_TRANSFER_BYTES).await.map_err(map_ssh_err)?;
        let len = bytes.len() as u64;
        std::fs::write(local_path, &bytes).map_err(|e| {
            ErrorInfo::new(ErrorKind::Internal, format!("Could not write `{local_path}`: {e}"), None)
        })?;
        self.audit(Some(id), "files_download", &format!("{remote_path} -> {local_path}"), Some(0));
        Ok(len)
    }

    /// Upload a local file over SFTP to `remote_path` (capped at [`MAX_FILE_TRANSFER_BYTES`]).
    pub async fn files_upload(
        &self,
        id: &DeviceId,
        local_path: &str,
        remote_path: &str,
    ) -> Result<u64, ErrorInfo> {
        let bytes = std::fs::read(local_path).map_err(|e| {
            ErrorInfo::new(ErrorKind::InvalidInput, format!("Could not read `{local_path}`: {e}"), None)
        })?;
        if bytes.len() > MAX_FILE_TRANSFER_BYTES {
            return Err(ErrorInfo::new(
                ErrorKind::InvalidInput,
                format!("File exceeds the {MAX_FILE_TRANSFER_BYTES}-byte transfer limit."),
                None,
            ));
        }
        let len = bytes.len() as u64;
        let (sess, _) = self.connected_session(id).await?;
        sess.sftp_write_bytes(remote_path, &bytes).await.map_err(map_ssh_err)?;
        self.audit(Some(id), "files_upload", &format!("{local_path} -> {remote_path}"), Some(0));
        Ok(len)
    }

    /// Query `journalctl` logs on `id`.
    pub async fn fetch_logs(&self, id: &DeviceId, query: &LogQuery) -> Result<String, ErrorInfo> {
        let cmd = build_journalctl_command(query)?;
        let out = self.exec(id, &cmd).await?;
        if out.exit_code != 0 && out.stdout.trim().is_empty() {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("journalctl failed (exit {}): {}", out.exit_code, out.stderr.trim()),
                None,
            ));
        }
        Ok(out.stdout)
    }

    /// Read Raspberry Pi `config.txt`, parsed toggles, and saved backup filenames.
    pub async fn read_boot_config(&self, id: &DeviceId) -> Result<BootConfig, ErrorInfo> {
        let locate = self
            .exec(
                id,
                "if [ -f /boot/firmware/config.txt ]; then echo /boot/firmware/config.txt; elif [ -f /boot/config.txt ]; then echo /boot/config.txt; fi",
            )
            .await?;
        let path = locate.stdout.trim().to_owned();
        if path.is_empty() {
            return Err(ErrorInfo::new(
                ErrorKind::Unsupported,
                "Could not find Raspberry Pi config.txt on this device.",
                Some("Checked /boot/firmware/config.txt and /boot/config.txt."),
            ));
        }
        let raw_out = self.exec(id, &format!("cat {}", shell_quote(&path))).await?;
        if raw_out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("Could not read {path}: {}", raw_out.stderr.trim()),
                None,
            ));
        }
        let backups_out = self
            .exec(id, "ls -1r /var/lib/pinas/backups 2>/dev/null | grep '^config\\.txt\\.' || true")
            .await?;
        let backups =
            backups_out.stdout.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect();
        let toggles = parse_boot_toggles(&raw_out.stdout);
        Ok(BootConfig { path, raw: raw_out.stdout, toggles, backups })
    }

    /// Back up the current `config.txt` and write `new_raw` atomically as root.
    pub async fn save_boot_config(&self, id: &DeviceId, new_raw: &str) -> Result<BootConfig, ErrorInfo> {
        if new_raw.trim().is_empty() {
            return Err(ErrorInfo::new(
                ErrorKind::InvalidInput,
                "Refusing to save an empty config.txt.",
                None,
            ));
        }
        let current = self.read_boot_config(id).await?;
        let path_q = shell_quote(&current.path);
        let dir = "/var/lib/pinas/backups";
        let normalized = new_raw.replace("\r\n", "\n");
        let eof = format!("PINAS_CFG_EOF_{}", Uuid::new_v4().simple());
        let script = format!(
            "#!/bin/bash\nset -e\n\
             TARGET={path_q}\n\
             mkdir -p {dir}\n\
             TS=$(date +%Y%m%d_%H%M%S)\n\
             cp -p \"$TARGET\" \"{dir}/config.txt.$TS\"\n\
             TMP=\"${{TARGET}}.pinas.tmp\"\n\
             cat <<'{eof}' > \"$TMP\"\n\
             {normalized}\n\
             {eof}\n\
             sync\n\
             mv \"$TMP\" \"$TARGET\"\n\
             sync\n"
        );
        let out = self.exec_sudo(id, &script, None).await?;
        self.audit(Some(id), "boot_config_save", &format!("updated {}", current.path), Some(out.exit_code));
        if out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("Failed to save config.txt (exit {}): {}", out.exit_code, out.stderr.trim()),
                None,
            ));
        }
        self.read_boot_config(id).await
    }

    /// Restore a previous `config.txt` backup (backing up the active file first).
    pub async fn restore_boot_config(
        &self,
        id: &DeviceId,
        backup_name: &str,
    ) -> Result<BootConfig, ErrorInfo> {
        let name = backup_name.trim();
        validate_backup_name(name)?;
        let current = self.read_boot_config(id).await?;
        let target_q = shell_quote(&current.path);
        let backup_q = shell_quote(&format!("/var/lib/pinas/backups/{name}"));
        let script = format!(
            "#!/bin/bash\nset -e\n\
             TARGET={target_q}\n\
             BACKUP={backup_q}\n\
             test -f \"$BACKUP\"\n\
             TS=$(date +%Y%m%d_%H%M%S)\n\
             cp -p \"$TARGET\" \"/var/lib/pinas/backups/config.txt.$TS\"\n\
             cp -p \"$BACKUP\" \"$TARGET\"\n\
             sync\n"
        );
        let out = self.exec_sudo(id, &script, None).await?;
        self.audit(Some(id), "boot_config_restore", &format!("restored {name}"), Some(out.exit_code));
        if out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("Failed to restore backup `{name}` (exit {}): {}", out.exit_code, out.stderr.trim()),
                None,
            ));
        }
        self.read_boot_config(id).await
    }

    /// Read core OS settings (hostname, timezone, Wi-Fi country code).
    pub async fn read_system_settings(&self, id: &DeviceId) -> Result<SystemSettings, ErrorInfo> {
        let script = r#"
h=$(hostnamectl --static 2>/dev/null || hostname)
tz=$(timedatectl show -p Timezone --value 2>/dev/null || cat /etc/timezone 2>/dev/null || echo UTC)
cc=""
if command -v iw >/dev/null 2>&1; then
  cc=$(iw reg get 2>/dev/null | awk '/^country /{sub(/:.*/,"",$2); if($2!="00"){print $2; exit}}')
fi
if [ -z "$cc" ] && [ -r /boot/firmware/cmdline.txt ]; then
  cc=$(grep -oE 'cfg80211\.ieee80211_regdom=[A-Z]{2}' /boot/firmware/cmdline.txt | head -n1 | cut -d= -f2)
fi
printf '%s\n%s\n%s\n' "$h" "$tz" "$cc"
"#;
        let out = self.exec(id, script).await?;
        let mut lines = out.stdout.lines();
        let hostname = lines.next().unwrap_or("").trim().to_owned();
        let timezone = lines.next().unwrap_or("UTC").trim().to_owned();
        let cc = lines.next().unwrap_or("").trim();
        let wifi_country = if cc.is_empty() { None } else { Some(cc.to_owned()) };
        Ok(SystemSettings { hostname, timezone, wifi_country })
    }

    /// Update the Pi's hostname and matching `127.0.1.1` `/etc/hosts` entry.
    pub async fn set_hostname(&self, id: &DeviceId, hostname: &str) -> Result<SystemSettings, ErrorInfo> {
        let h = hostname.trim();
        validate_hostname(h)?;
        let h_q = shell_quote(h);
        let script = format!(
            "#!/bin/bash\nset -e\n\
             hostnamectl set-hostname {h_q}\n\
             if grep -q '^127\\.0\\.1\\.1' /etc/hosts; then\n\
               sed -i \"s/^127\\.0\\.1\\.1.*/127.0.1.1\\t{h}/\" /etc/hosts\n\
             else\n\
               printf '127.0.1.1\\t%s\\n' {h_q} >> /etc/hosts\n\
             fi\n"
        );
        let out = self.exec_sudo(id, &script, None).await?;
        self.audit(Some(id), "set_hostname", h, Some(out.exit_code));
        if out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("Failed to set hostname (exit {}): {}", out.exit_code, out.stderr.trim()),
                None,
            ));
        }
        self.read_system_settings(id).await
    }

    /// Update the Pi's system timezone.
    pub async fn set_timezone(&self, id: &DeviceId, timezone: &str) -> Result<SystemSettings, ErrorInfo> {
        let tz = timezone.trim();
        validate_timezone(tz)?;
        let script = format!("#!/bin/bash\nset -e\ntimedatectl set-timezone {}\n", shell_quote(tz));
        let out = self.exec_sudo(id, &script, None).await?;
        self.audit(Some(id), "set_timezone", tz, Some(out.exit_code));
        if out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("Failed to set timezone (exit {}): {}", out.exit_code, out.stderr.trim()),
                None,
            ));
        }
        self.read_system_settings(id).await
    }

    /// Update the Pi's Wi-Fi regulatory domain country code.
    pub async fn set_wifi_country(
        &self,
        id: &DeviceId,
        country_code: &str,
    ) -> Result<SystemSettings, ErrorInfo> {
        let code = country_code.trim().to_ascii_uppercase();
        validate_wifi_country(&code)?;
        let code_q = shell_quote(&code);
        let script = format!(
            "#!/bin/bash\nset -e\n\
             if command -v raspi-config >/dev/null 2>&1; then\n\
               raspi-config nonint do_wifi_country {code_q}\n\
             else\n\
               iw reg set {code_q}\n\
             fi\n"
        );
        let out = self.exec_sudo(id, &script, None).await?;
        self.audit(Some(id), "set_wifi_country", &code, Some(out.exit_code));
        if out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("Failed to set Wi-Fi country (exit {}): {}", out.exit_code, out.stderr.trim()),
                None,
            ));
        }
        self.read_system_settings(id).await
    }

    /// Change the SSH login user's Linux password using `chpasswd`.
    ///
    /// The password is never passed on a process command line and is immediately registered
    /// with the [`SecretRedactor`]. If a sudo password is saved in the vault, it is updated
    /// in place after `chpasswd` succeeds.
    pub async fn change_user_password(&self, id: &DeviceId, new_password: &str) -> Result<(), ErrorInfo> {
        if new_password.contains(['\n', '\r', '\0']) {
            return Err(ErrorInfo::new(
                ErrorKind::InvalidInput,
                "Password cannot contain newline or NUL characters.",
                None,
            ));
        }
        if new_password.len() < 4 {
            return Err(ErrorInfo::new(
                ErrorKind::InvalidInput,
                "Password must be at least 4 characters long.",
                None,
            ));
        }
        self.redactor.register(new_password);
        let cred = self.store.get_credential(id).map_err(map_store_err)?.ok_or_else(|| {
            ErrorInfo::new(ErrorKind::InvalidInput, "No credentials stored for device.", None)
        })?;
        let pair = format!("{}:{new_password}", cred.username);
        let script = format!("#!/bin/bash\nset -e\nprintf '%s\\n' {} | chpasswd\n", shell_quote(&pair));
        let out = self.exec_sudo(id, &script, None).await?;
        self.audit(
            Some(id),
            "change_password",
            &format!("changed password for {}", cred.username),
            Some(out.exit_code),
        );
        if out.exit_code != 0 {
            return Err(ErrorInfo::new(
                ErrorKind::CommandFailed,
                format!("Failed to change password (exit {}): {}", out.exit_code, out.stderr.trim()),
                None,
            ));
        }
        if cred.sudo_password_stored {
            let _ = self.vault.set(&SecretRef::for_device(id, "sudo-pw"), new_password.as_bytes());
        }
        Ok(())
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
