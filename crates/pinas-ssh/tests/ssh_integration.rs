//! In-process `russh::server` integration tests for `pinas-ssh`.
//!
//! Runs on every OS (Windows/macOS/Linux) in CI without Docker or a live Pi.

use pinas_protocol::{Endpoint, EndpointKind};
use pinas_ssh::{
    Auth, HostKeyPolicy, SshError, SshSession, SshTarget, TerminalChunk, generate_ed25519_keypair,
    probe_host_key,
};
use russh::keys::{Algorithm, HashAlg, PrivateKey};
use russh::server::{Auth as ServerAuth, Msg, Server as _, Session, VerifiedPublicKey};
use russh::{Channel, ChannelId, server};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use zeroize::Zeroizing;

#[derive(Clone)]
struct MockServer {
    accepted_keys: Arc<Mutex<Vec<String>>>,
    pty_channels: Arc<Mutex<HashMap<ChannelId, bool>>>,
}

impl server::Server for MockServer {
    type Handler = Self;

    fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Self {
        self.clone()
    }
}

impl server::Handler for MockServer {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<ServerAuth, Self::Error> {
        if user == "aniket" && password == "secret-pw" {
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
        let allowed = self.accepted_keys.lock().unwrap().contains(&fp);
        if allowed { Ok(ServerAuth::Accept) } else { Ok(ServerAuth::reject()) }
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

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        _term: &str,
        _col_width: u32,
        _row_height: u32,
        _pix_width: u32,
        _pix_height: u32,
        _modes: &[(russh::Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.pty_channels.lock().unwrap().insert(channel, true);
        session.channel_success(channel)?;
        Ok(())
    }

    async fn shell_request(&mut self, channel: ChannelId, session: &mut Session) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        session.data(channel, b"pinas-mock-shell$ ".to_vec())?;
        Ok(())
    }

    async fn window_change_request(
        &mut self,
        channel: ChannelId,
        col_width: u32,
        row_height: u32,
        _pix_width: u32,
        _pix_height: u32,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.data(channel, format!("[resize:{col_width}x{row_height}]").into_bytes())?;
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
            session.exit_status_request(channel, 0)?;
        } else if cmd.trim() == "echo hello && echo err >&2" {
            session.data(channel, b"hello\n".to_vec())?;
            session.extended_data(channel, 1, b"err\n".to_vec())?;
            session.exit_status_request(channel, 0)?;
        } else if cmd.trim() == "fail-42" {
            session.extended_data(channel, 1, b"boom\n".to_vec())?;
            session.exit_status_request(channel, 42)?;
        } else {
            session.data(channel, format!("ran:{cmd}").into_bytes())?;
            session.exit_status_request(channel, 0)?;
        }
        session.eof(channel)?;
        session.close(channel)?;
        Ok(())
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if self.pty_channels.lock().unwrap().contains_key(&channel) {
            if data == b"exit\n" {
                session.exit_status_request(channel, 0)?;
                session.eof(channel)?;
                session.close(channel)?;
            } else {
                session.data(channel, data.to_vec())?;
            }
        }
        Ok(())
    }
}

async fn start_mock_server() -> (u16, String, Arc<Mutex<Vec<String>>>) {
    let host_key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
    let fp = host_key.public_key().fingerprint(HashAlg::Sha256).to_string();
    let accepted_keys = Arc::new(Mutex::new(Vec::new()));
    let config = Arc::new(server::Config {
        auth_rejection_time: Duration::from_millis(50),
        auth_rejection_time_initial: Some(Duration::from_millis(0)),
        keys: vec![host_key],
        ..Default::default()
    });
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut srv = MockServer {
        accepted_keys: Arc::clone(&accepted_keys),
        pty_channels: Arc::new(Mutex::new(HashMap::new())),
    };
    tokio::spawn(async move {
        let _ = srv.run_on_socket(config, &listener).await;
    });
    (port, fp, accepted_keys)
}

fn target(port: u16) -> SshTarget {
    SshTarget {
        endpoint: Endpoint { kind: EndpointKind::Lan, host: "127.0.0.1".into(), port, priority: 10 },
        username: "aniket".into(),
    }
}

#[tokio::test]
async fn probe_trust_auth_exec_and_pty() {
    let (port, expected_fp, accepted_keys) = start_mock_server().await;
    let t = Duration::from_secs(5);

    // 1. Host key probe matches server key
    let probe = probe_host_key("127.0.0.1", port, t).await.unwrap();
    assert_eq!(probe.sha256, expected_fp);
    assert_eq!(probe.algorithm, "ssh-ed25519");

    // 2. HostKeyMismatch hard stop
    let err = SshSession::connect(
        &target(port),
        &Auth::Password(Zeroizing::new("secret-pw".into())),
        HostKeyPolicy::ExpectFingerprint("SHA256:wrong".into()),
        t,
    )
    .await
    .err()
    .unwrap();
    assert!(matches!(err, SshError::HostKeyMismatch { .. }), "got {err:?}");

    // 3. Wrong password -> AuthFailed
    let err = SshSession::connect(
        &target(port),
        &Auth::Password(Zeroizing::new("bad".into())),
        HostKeyPolicy::ExpectFingerprint(expected_fp.clone()),
        t,
    )
    .await
    .err()
    .unwrap();
    assert!(matches!(err, SshError::AuthFailed), "got {err:?}");

    // 4. Password auth -> exec -> install key -> reconnect with key
    let (sess, _) = SshSession::connect(
        &target(port),
        &Auth::Password(Zeroizing::new("secret-pw".into())),
        HostKeyPolicy::ExpectFingerprint(expected_fp.clone()),
        t,
    )
    .await
    .unwrap();
    assert!(sess.is_alive());

    let out = sess.exec("echo hello && echo err >&2", t).await.unwrap();
    assert_eq!(out.exit_code, 0);
    assert_eq!(out.stdout, "hello\n");
    assert_eq!(out.stderr, "err\n");

    let out = sess.exec("fail-42", t).await.unwrap();
    assert_eq!(out.exit_code, 42);
    assert_eq!(out.stderr, "boom\n");

    let kp = generate_ed25519_keypair("pinas-test").unwrap();
    sess.install_public_key(&kp.public_openssh).await.unwrap();
    accepted_keys.lock().unwrap().push(kp.fingerprint.clone());
    sess.close().await;

    let (key_sess, _) = SshSession::connect(
        &target(port),
        &Auth::PrivateKeyPem(kp.private_pem),
        HostKeyPolicy::ExpectFingerprint(expected_fp),
        t,
    )
    .await
    .unwrap();

    // 5. PTY shell echo, resize, and exit
    let shell = key_sess.open_pty_shell(80, 24).await.unwrap();
    let mut rx = shell.take_output().unwrap();
    shell.write(b"ping").await.unwrap();
    shell.resize(120, 40).await.unwrap();
    shell.write(b"exit\n").await.unwrap();

    let mut combined = String::new();
    let mut saw_closed = false;
    while let Some(chunk) = tokio::time::timeout(t, rx.recv()).await.unwrap() {
        match chunk {
            TerminalChunk::Data(b) => combined.push_str(&String::from_utf8_lossy(&b)),
            TerminalChunk::Closed(code) => {
                assert_eq!(code, Some(0));
                saw_closed = true;
                break;
            }
        }
    }
    assert!(saw_closed);
    assert!(combined.contains("pinas-mock-shell$"), "output: {combined}");
    assert!(combined.contains("ping"), "output: {combined}");
    assert!(combined.contains("[resize:120x40]"), "output: {combined}");
    key_sess.close().await;
}
