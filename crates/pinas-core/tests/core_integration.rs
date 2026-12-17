//! End-to-end integration tests for `PiNasCore` using an in-process `russh` server.

use pinas_core::PiNasCore;
use pinas_core::protocol::{AddDeviceRequest, ConnectionState, Endpoint, EndpointKind};
use pinas_core::store::{MemoryVault, Store};
use russh::keys::{Algorithm, HashAlg, PrivateKey};
use russh::server::{Auth as ServerAuth, Msg, Server as _, Session, VerifiedPublicKey};
use russh::{Channel, ChannelId, server};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

#[derive(Clone)]
struct FakePi {
    accepted_keys: Arc<Mutex<Vec<String>>>,
}

impl server::Server for FakePi {
    type Handler = Self;
    fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Self {
        self.clone()
    }
}

impl server::Handler for FakePi {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<ServerAuth, Self::Error> {
        if user == "aniket" && password == "MySecretPass99" {
            Ok(ServerAuth::Accept)
        } else {
            Ok(ServerAuth::reject())
        }
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<ServerAuth, Self::Error> {
        if user != "aniket" {
            return Ok(ServerAuth::reject());
        }
        let fp = key.public_key.fingerprint(HashAlg::Sha256).to_string();
        if self.accepted_keys.lock().unwrap().contains(&fp) {
            Ok(ServerAuth::Accept)
        } else {
            Ok(ServerAuth::reject())
        }
    }

    async fn channel_open_session(
        &mut self,
        _channel: Channel<Msg>,
        reply: server::ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let cmd = String::from_utf8_lossy(data);
        session.channel_success(channel)?;
        if cmd.contains("authorized_keys") {
            // Simulate ~/.ssh/authorized_keys capture by extracting the ssh-ed25519 pubkey fingerprint.
            for tok in cmd.split('\'') {
                if tok.starts_with("ssh-ed25519 ")
                    && let Ok(pk) = russh::keys::PublicKey::from_openssh(tok)
                {
                    let fp = pk.fingerprint(HashAlg::Sha256).to_string();
                    self.accepted_keys.lock().unwrap().push(fp);
                }
            }
            session.exit_status_request(channel, 0)?;
        } else if cmd.contains("/proc/device-tree/model") {
            let inv = r#"{"model":"Raspberry Pi Zero 2 W Rev 1.0","hostname":"RP","os_pretty":"Debian GNU/Linux 13 (trixie)","debian_version":"13","kernel":"6.18.65","arch":"aarch64","ram_total_mb":415,"disk_root_total_kb":61865984,"disk_root_avail_kb":56623104,"interfaces":[{"name":"wlan0","ipv4":"10.59.186.77/24","state":"up"}]}"#;
            session.data(channel, format!("{inv}\n").into_bytes())?;
            session.exit_status_request(channel, 0)?;
        } else {
            session.data(channel, format!("ok:{cmd}\n").into_bytes())?;
            session.exit_status_request(channel, 0)?;
        }
        session.eof(channel)?;
        session.close(channel)?;
        Ok(())
    }
}

async fn spawn_fake_pi() -> u16 {
    let host_key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
    let config = Arc::new(server::Config {
        auth_rejection_time: std::time::Duration::from_millis(50),
        auth_rejection_time_initial: Some(std::time::Duration::from_millis(0)),
        keys: vec![host_key],
        ..Default::default()
    });
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut srv = FakePi { accepted_keys: Arc::new(Mutex::new(Vec::new())) };
    tokio::spawn(async move {
        let _ = srv.run_on_socket(config, &listener).await;
    });
    port
}

async fn unused_port() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    listener.local_addr().unwrap().port()
}

#[tokio::test]
async fn onboard_redaction_and_endpoint_failover() {
    let live_port = spawn_fake_pi().await;
    let dead_port = unused_port().await;

    let store = Store::open_in_memory().unwrap();
    let vault = Arc::new(MemoryVault::default());
    let core = PiNasCore::with_store_and_vault(store, vault);

    let probe = core.probe_host("127.0.0.1", live_port).await.unwrap();
    let dev = core
        .onboard_device(AddDeviceRequest {
            name: "My Zero 2 W".into(),
            board_id: None,
            host: "127.0.0.1".into(),
            port: live_port,
            endpoint_kind: EndpointKind::Lan,
            username: "aniket".into(),
            password: Some("MySecretPass99".into()),
            save_sudo_password: true,
            expected_host_key: Some(probe.sha256),
        })
        .await
        .unwrap();

    assert_eq!(dev.board_id.as_deref(), Some("pi-zero-2-w"));
    assert_eq!(dev.hostname, "RP");
    assert!(dev.sudo_saved);

    // Add a higher-priority endpoint pointing to a closed port, then disconnect and exec.
    // SessionPool must fail over from dead_port (priority 5) to live_port (priority 20).
    core.add_endpoint(
        &dev.id,
        Endpoint { kind: EndpointKind::Usb, host: "127.0.0.1".into(), port: dead_port, priority: 5 },
    )
    .unwrap();
    let disconnected = core.disconnect_device(&dev.id).await.unwrap();
    assert_eq!(disconnected.state, ConnectionState::Idle);

    // Include the secret in command + stdout to verify redaction scrubs both output and audit log.
    let out = core.exec(&dev.id, "echo MySecretPass99").await.unwrap();
    assert!(!out.stdout.contains("MySecretPass99"));
    assert!(out.stdout.contains("[REDACTED]"));

    let after = core.get_device(&dev.id).unwrap();
    assert_eq!(
        after.state,
        ConnectionState::Connected {
            endpoint: Endpoint {
                kind: EndpointKind::Lan,
                host: "127.0.0.1".into(),
                port: live_port,
                priority: 20
            }
        }
    );

    let audits = core.list_audit(Some(&dev.id), 20).unwrap();
    assert!(audits.iter().all(|a| !a.command.contains("MySecretPass99")));
    assert!(audits.iter().any(|a| a.command.contains("[REDACTED]")));
}
