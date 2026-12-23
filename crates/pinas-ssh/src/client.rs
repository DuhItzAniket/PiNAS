//! Pure-Rust SSH/SFTP/PTY client powered by `russh`.

use crate::{SshTarget, job_script_path, shell_quote, sudo_noninteractive_command, sudo_script_command};
use pinas_protocol::{ExecOutput, FileEntry, ProbeHostResult};
use russh::keys::{HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate, decode_secret_key};
use russh::{ChannelMsg, Disconnect, client};
use russh_sftp::client::SftpSession;
use russh_sftp::protocol::{FileAttributes, OpenFlags};
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;
use zeroize::Zeroizing;

/// Errors returned by the SSH transport.
#[derive(Debug, thiserror::Error)]
pub enum SshError {
    /// TCP connection refused, reset, or host unreachable.
    #[error("cannot reach {host}:{port}: {reason}")]
    Unreachable {
        /// Target hostname or IP.
        host: String,
        /// Target port.
        port: u16,
        /// Underlying failure details.
        reason: String,
    },
    /// Operation timed out.
    #[error("timed out after {0:?}")]
    Timeout(Duration),
    /// Server host key did not match the trusted fingerprint.
    #[error("host key mismatch (expected {expected}, got {presented})")]
    HostKeyMismatch {
        /// Trusted SHA256 fingerprint.
        expected: String,
        /// Fingerprint presented by the server.
        presented: String,
    },
    /// Username, password, or private key was rejected.
    #[error("authentication failed")]
    AuthFailed,
    /// Invalid SSH key format.
    #[error("invalid SSH key: {0}")]
    KeyError(String),
    /// Channel / command execution failure.
    #[error("SSH channel error: {0}")]
    Channel(String),
    /// SFTP subsystem failure.
    #[error("SFTP error: {0}")]
    Sftp(String),
    /// Protocol or handshake failure.
    #[error("SSH protocol error: {0}")]
    Protocol(String),
}

/// Authentication material for connecting to a Pi.
#[derive(Clone)]
pub enum Auth {
    /// Password authentication.
    Password(Zeroizing<String>),
    /// Unencrypted OpenSSH private key (PEM).
    PrivateKeyPem(Zeroizing<String>),
}

impl fmt::Debug for Auth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Password(_) => f.write_str("Auth::Password([REDACTED])"),
            Self::PrivateKeyPem(_) => f.write_str("Auth::PrivateKeyPem([REDACTED])"),
        }
    }
}

/// Policy for checking the remote server's SSH host key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostKeyPolicy {
    /// Capture the key fingerprint during handshake (used for TOFU probing).
    ProbeOnly,
    /// Require an exact SHA256 fingerprint match (hard stop on mismatch).
    ExpectFingerprint(String),
    /// Accept any host key (tests only).
    TrustAny,
}

#[derive(Clone)]
struct ClientHandler {
    policy: HostKeyPolicy,
    seen: Arc<Mutex<Option<(String, String)>>>,
}

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let pk = server_public_key.public_key();
        let algo = pk.algorithm().to_string();
        let fp = pk.fingerprint(HashAlg::Sha256).to_string();
        if let Ok(mut guard) = self.seen.lock() {
            *guard = Some((algo, fp.clone()));
        }
        match &self.policy {
            HostKeyPolicy::ProbeOnly | HostKeyPolicy::TrustAny => Ok(true),
            HostKeyPolicy::ExpectFingerprint(expected) => Ok(expected == &fp),
        }
    }
}

fn ssh_client_config() -> Arc<client::Config> {
    Arc::new(client::Config {
        inactivity_timeout: Some(Duration::from_secs(60)),
        keepalive_interval: Some(Duration::from_secs(15)),
        keepalive_max: 3,
        ..Default::default()
    })
}

async fn connect_raw(
    host: &str,
    port: u16,
    policy: HostKeyPolicy,
    timeout: Duration,
) -> Result<(client::Handle<ClientHandler>, ProbeHostResult), SshError> {
    let seen = Arc::new(Mutex::new(None));
    let handler = ClientHandler { policy: policy.clone(), seen: Arc::clone(&seen) };
    let res =
        tokio::time::timeout(timeout, client::connect(ssh_client_config(), (host, port), handler)).await;
    let handle = match res {
        Err(_) => return Err(SshError::Timeout(timeout)),
        Ok(Ok(h)) => h,
        Ok(Err(e)) => {
            if let HostKeyPolicy::ExpectFingerprint(expected) = &policy
                && let Ok(guard) = seen.lock()
                && let Some((_, presented)) = guard.as_ref()
                && expected != presented
            {
                return Err(SshError::HostKeyMismatch {
                    expected: expected.clone(),
                    presented: presented.clone(),
                });
            }
            return Err(map_connect_err(host, port, e));
        }
    };

    let (algorithm, sha256) =
        seen.lock().ok().and_then(|g| g.clone()).unwrap_or_else(|| ("unknown".into(), String::new()));

    Ok((handle, ProbeHostResult { host: host.to_owned(), port, algorithm, sha256 }))
}

fn map_connect_err(host: &str, port: u16, e: russh::Error) -> SshError {
    match e {
        russh::Error::IO(io) => SshError::Unreachable { host: host.to_owned(), port, reason: io.to_string() },
        russh::Error::UnknownKey => SshError::HostKeyMismatch {
            expected: "trusted host key".into(),
            presented: "mismatched key".into(),
        },
        other => SshError::Protocol(other.to_string()),
    }
}

/// Probe an SSH host to retrieve its host-key algorithm and SHA256 fingerprint (TOFU).
pub async fn probe_host_key(host: &str, port: u16, timeout: Duration) -> Result<ProbeHostResult, SshError> {
    let (handle, probe) = connect_raw(host, port, HostKeyPolicy::ProbeOnly, timeout).await?;
    let _ = handle.disconnect(Disconnect::ByApplication, "", "en").await;
    Ok(probe)
}

/// An authenticated SSH connection.
pub struct SshSession {
    handle: client::Handle<ClientHandler>,
}

impl SshSession {
    /// Connect, verify the host key per `policy`, and authenticate with `auth`.
    pub async fn connect(
        target: &SshTarget,
        auth: &Auth,
        policy: HostKeyPolicy,
        timeout: Duration,
    ) -> Result<(Self, ProbeHostResult), SshError> {
        let (mut handle, probe) =
            connect_raw(&target.endpoint.host, target.endpoint.port, policy, timeout).await?;

        let auth_res = match auth {
            Auth::Password(pw) => handle
                .authenticate_password(&target.username, pw.as_str())
                .await
                .map_err(|e| SshError::Protocol(e.to_string()))?,
            Auth::PrivateKeyPem(pem) => {
                let key = decode_secret_key(pem, None).map_err(|e| SshError::KeyError(e.to_string()))?;
                let hash_alg = handle
                    .best_supported_rsa_hash()
                    .await
                    .map_err(|e| SshError::Protocol(e.to_string()))?
                    .flatten();
                handle
                    .authenticate_publickey(
                        &target.username,
                        PrivateKeyWithHashAlg::new(Arc::new(key), hash_alg),
                    )
                    .await
                    .map_err(|e| SshError::Protocol(e.to_string()))?
            }
        };

        if !auth_res.success() {
            let _ = handle.disconnect(Disconnect::ByApplication, "", "en").await;
            return Err(SshError::AuthFailed);
        }

        Ok((Self { handle }, probe))
    }

    /// True if the underlying SSH transport is still open.
    pub fn is_alive(&self) -> bool {
        !self.handle.is_closed()
    }

    /// Disconnect cleanly.
    pub async fn close(&self) {
        let _ = self.handle.disconnect(Disconnect::ByApplication, "", "en").await;
    }

    /// Execute a command on an exec channel without a PTY.
    pub async fn exec(&self, command: &str, timeout: Duration) -> Result<ExecOutput, SshError> {
        self.exec_with_stdin(command, None, timeout).await
    }

    async fn exec_with_stdin(
        &self,
        command: &str,
        stdin_bytes: Option<&[u8]>,
        timeout: Duration,
    ) -> Result<ExecOutput, SshError> {
        let fut = async {
            let mut channel =
                self.handle.channel_open_session().await.map_err(|e| SshError::Channel(e.to_string()))?;
            channel.exec(true, command).await.map_err(|e| SshError::Channel(e.to_string()))?;

            if let Some(input) = stdin_bytes {
                channel.data(input).await.map_err(|e| SshError::Channel(e.to_string()))?;
                channel.eof().await.map_err(|e| SshError::Channel(e.to_string()))?;
            }

            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let mut exit_code = None;
            while let Some(msg) = channel.wait().await {
                match msg {
                    ChannelMsg::Data { data } => stdout.extend_from_slice(&data),
                    ChannelMsg::ExtendedData { data, ext: 1 } => stderr.extend_from_slice(&data),
                    ChannelMsg::ExitStatus { exit_status } => exit_code = Some(exit_status as i32),
                    _ => {}
                }
            }
            Ok(ExecOutput {
                exit_code: exit_code.unwrap_or(-1),
                stdout: String::from_utf8_lossy(&stdout).into_owned(),
                stderr: String::from_utf8_lossy(&stderr).into_owned(),
            })
        };
        tokio::time::timeout(timeout, fut).await.map_err(|_| SshError::Timeout(timeout))?
    }

    /// Upload a bash script via SFTP (`0700`) and run it as root using `sudo -S` without a PTY.
    ///
    /// Feeding the password via stdin without a PTY avoids echoing it into the output stream.
    pub async fn exec_sudo(
        &self,
        script: &str,
        sudo_password: Option<&str>,
        timeout: Duration,
    ) -> Result<ExecOutput, SshError> {
        let remote_path = job_script_path(&uuid::Uuid::new_v4().to_string());
        let normalized = script.replace("\r\n", "\n");

        let sftp = self.open_sftp().await?;
        let write_res: Result<(), SshError> = async {
            let mut file = sftp
                .open_with_flags(&remote_path, OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE)
                .await
                .map_err(|e| SshError::Sftp(e.to_string()))?;
            file.write_all(normalized.as_bytes()).await.map_err(|e| SshError::Sftp(e.to_string()))?;
            file.shutdown().await.map_err(|e| SshError::Sftp(e.to_string()))?;
            sftp.set_metadata(
                &remote_path,
                FileAttributes { permissions: Some(0o700), ..Default::default() },
            )
            .await
            .map_err(|e| SshError::Sftp(e.to_string()))?;
            Ok(())
        }
        .await;

        if let Err(err) = write_res {
            let _ = sftp.remove_file(&remote_path).await;
            let _ = sftp.close().await;
            return Err(err);
        }

        let cmd = if sudo_password.is_some() {
            sudo_script_command(&remote_path)
        } else {
            sudo_noninteractive_command(&remote_path)
        };
        let stdin_payload = sudo_password.map(|pw| Zeroizing::new(format!("{pw}\n")));
        let res = self.exec_with_stdin(&cmd, stdin_payload.as_ref().map(|z| z.as_bytes()), timeout).await;

        let _ = sftp.remove_file(&remote_path).await;
        let _ = sftp.close().await;
        res
    }

    /// Idempotently install `public_key_openssh` into `~/.ssh/authorized_keys` (`0700` / `0600`).
    pub async fn install_public_key(&self, public_key_openssh: &str) -> Result<(), SshError> {
        let key_line = public_key_openssh.trim();
        let script = format!(
            "mkdir -p ~/.ssh && chmod 700 ~/.ssh && touch ~/.ssh/authorized_keys && \
             (grep -qF {q} ~/.ssh/authorized_keys || printf '%s\\n' {q} >> ~/.ssh/authorized_keys) && \
             chmod 600 ~/.ssh/authorized_keys",
            q = shell_quote(key_line)
        );
        let out = self.exec(&script, Duration::from_secs(15)).await?;
        if out.exit_code != 0 {
            return Err(SshError::Channel(format!(
                "failed to install SSH key (exit {}): {}",
                out.exit_code,
                out.stderr.trim()
            )));
        }
        Ok(())
    }

    /// Open an SFTP subsystem session over this SSH connection.
    pub async fn open_sftp(&self) -> Result<SftpSession, SshError> {
        let channel = self.handle.channel_open_session().await.map_err(|e| SshError::Sftp(e.to_string()))?;
        channel.request_subsystem(true, "sftp").await.map_err(|e| SshError::Sftp(e.to_string()))?;
        SftpSession::new(channel.into_stream()).await.map_err(|e| SshError::Sftp(e.to_string()))
    }

    /// List entries inside `path`, sorted directories first then alphabetically.
    pub async fn sftp_list_dir(&self, path: &str) -> Result<Vec<FileEntry>, SshError> {
        let dir_path = normalize_posix_dir(path);
        let sftp = self.open_sftp().await?;
        let res = async {
            let rd = sftp.read_dir(&dir_path).await.map_err(|e| SshError::Sftp(e.to_string()))?;
            let mut entries = Vec::new();
            for item in rd {
                let name = item.file_name();
                if name == "." || name == ".." {
                    continue;
                }
                let meta = item.metadata();
                let is_dir = item.file_type().is_dir();
                let full_path = join_posix(&dir_path, &name);
                entries.push(FileEntry {
                    name,
                    path: full_path,
                    is_dir,
                    size: meta.size.unwrap_or(0),
                    permissions: meta.permissions,
                    modified: meta.mtime.map(u64::from),
                });
            }
            entries.sort_by(|a, b| {
                b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
            Ok(entries)
        }
        .await;
        let _ = sftp.close().await;
        res
    }

    /// Create a directory at `path` over SFTP.
    pub async fn sftp_mkdir(&self, path: &str) -> Result<(), SshError> {
        let sftp = self.open_sftp().await?;
        let res = sftp.create_dir(path).await.map_err(|e| SshError::Sftp(e.to_string()));
        let _ = sftp.close().await;
        res
    }

    /// Rename or move a file or directory over SFTP.
    pub async fn sftp_rename(&self, old_path: &str, new_path: &str) -> Result<(), SshError> {
        let sftp = self.open_sftp().await?;
        let res = sftp.rename(old_path, new_path).await.map_err(|e| SshError::Sftp(e.to_string()));
        let _ = sftp.close().await;
        res
    }

    /// Remove a file or empty directory over SFTP.
    pub async fn sftp_remove(&self, path: &str, is_dir: bool) -> Result<(), SshError> {
        let sftp = self.open_sftp().await?;
        let res = if is_dir {
            sftp.remove_dir(path).await.map_err(|e| SshError::Sftp(e.to_string()))
        } else {
            sftp.remove_file(path).await.map_err(|e| SshError::Sftp(e.to_string()))
        };
        let _ = sftp.close().await;
        res
    }

    /// Read up to `max_bytes` from a remote file over SFTP.
    pub async fn sftp_read_bytes(&self, path: &str, max_bytes: usize) -> Result<Vec<u8>, SshError> {
        let sftp = self.open_sftp().await?;
        let res = async {
            let mut file = sftp
                .open_with_flags(path, OpenFlags::READ)
                .await
                .map_err(|e| SshError::Sftp(e.to_string()))?;
            let meta = file.metadata().await.map_err(|e| SshError::Sftp(e.to_string()))?;
            if meta.size.is_some_and(|s| s > max_bytes as u64) {
                return Err(SshError::Sftp(format!(
                    "file exceeds maximum allowed preview/read size ({max_bytes} bytes)"
                )));
            }
            let mut buf = Vec::new();
            file.read_to_end(&mut buf).await.map_err(|e| SshError::Sftp(e.to_string()))?;
            if buf.len() > max_bytes {
                return Err(SshError::Sftp(format!(
                    "file exceeds maximum allowed preview/read size ({max_bytes} bytes)"
                )));
            }
            Ok(buf)
        }
        .await;
        let _ = sftp.close().await;
        res
    }

    /// Write raw bytes to a remote file over SFTP (creating or truncating it).
    pub async fn sftp_write_bytes(&self, path: &str, data: &[u8]) -> Result<(), SshError> {
        let sftp = self.open_sftp().await?;
        let res = async {
            let mut file = sftp
                .open_with_flags(path, OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE)
                .await
                .map_err(|e| SshError::Sftp(e.to_string()))?;
            file.write_all(data).await.map_err(|e| SshError::Sftp(e.to_string()))?;
            file.shutdown().await.map_err(|e| SshError::Sftp(e.to_string()))?;
            Ok(())
        }
        .await;
        let _ = sftp.close().await;
        res
    }

    /// Open an interactive PTY shell (`xterm-256color`) and stream its output.
    pub async fn open_pty_shell(&self, cols: u32, rows: u32) -> Result<PtyShell, SshError> {
        let channel =
            self.handle.channel_open_session().await.map_err(|e| SshError::Channel(e.to_string()))?;
        channel
            .request_pty(false, "xterm-256color", cols.max(20), rows.max(5), 0, 0, &[])
            .await
            .map_err(|e| SshError::Channel(e.to_string()))?;
        channel.request_shell(true).await.map_err(|e| SshError::Channel(e.to_string()))?;

        let (mut read_half, write_half) = channel.split();
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut exit_code = None;
            while let Some(msg) = read_half.wait().await {
                match msg {
                    ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } => {
                        if tx.send(TerminalChunk::Data(data.to_vec())).is_err() {
                            return;
                        }
                    }
                    ChannelMsg::ExitStatus { exit_status } => exit_code = Some(exit_status as i32),
                    ChannelMsg::Eof | ChannelMsg::Close => break,
                    _ => {}
                }
            }
            let _ = tx.send(TerminalChunk::Closed(exit_code));
        });

        Ok(PtyShell { write_half, output: Mutex::new(Some(rx)) })
    }

    /// Spawn a remote command without a PTY, exposing line-delimited stdout/stderr and stdin.
    /// Used by `acp_stdio` AI agents (JSON-RPC 2.0 over SSH with zero open network ports).
    pub async fn spawn_stdio(&self, command: &str) -> Result<StdioProcess, SshError> {
        let channel =
            self.handle.channel_open_session().await.map_err(|e| SshError::Channel(e.to_string()))?;
        channel.exec(true, command).await.map_err(|e| SshError::Channel(e.to_string()))?;
        let (mut read_half, write_half) = channel.split();
        let (tx, rx) = mpsc::unbounded_channel();

        tokio::spawn(async move {
            let mut out_buf = Vec::<u8>::new();
            let mut err_buf = Vec::<u8>::new();
            let mut exit_code = None;

            let flush_lines = |buf: &mut Vec<u8>, is_err: bool, tx: &mpsc::UnboundedSender<StdioEvent>| {
                while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                    let line_bytes: Vec<u8> = buf.drain(..=pos).collect();
                    let line = String::from_utf8_lossy(&line_bytes).trim_end_matches(['\r', '\n']).to_owned();
                    let ev = if is_err { StdioEvent::StderrLine(line) } else { StdioEvent::StdoutLine(line) };
                    if tx.send(ev).is_err() {
                        return false;
                    }
                }
                true
            };

            while let Some(msg) = read_half.wait().await {
                match msg {
                    ChannelMsg::Data { data } => {
                        out_buf.extend_from_slice(&data);
                        if !flush_lines(&mut out_buf, false, &tx) {
                            return;
                        }
                    }
                    ChannelMsg::ExtendedData { data, ext: 1 } => {
                        err_buf.extend_from_slice(&data);
                        if !flush_lines(&mut err_buf, true, &tx) {
                            return;
                        }
                    }
                    ChannelMsg::ExitStatus { exit_status } => exit_code = Some(exit_status as i32),
                    ChannelMsg::Eof | ChannelMsg::Close => break,
                    _ => {}
                }
            }
            if !out_buf.is_empty() {
                let _ = tx.send(StdioEvent::StdoutLine(
                    String::from_utf8_lossy(&out_buf).trim_end_matches(['\r', '\n']).to_owned(),
                ));
            }
            if !err_buf.is_empty() {
                let _ = tx.send(StdioEvent::StderrLine(
                    String::from_utf8_lossy(&err_buf).trim_end_matches(['\r', '\n']).to_owned(),
                ));
            }
            let _ = tx.send(StdioEvent::Closed(exit_code));
        });

        Ok(StdioProcess { write_half, events: Mutex::new(Some(rx)) })
    }

    /// Open a `direct-tcpip` SSH tunnel stream to `host:port` as seen from the Pi.
    pub async fn open_direct_tcpip(
        &self,
        host: &str,
        port: u16,
    ) -> Result<russh::ChannelStream<client::Msg>, SshError> {
        let channel = self
            .handle
            .channel_open_direct_tcpip(host, u32::from(port), "127.0.0.1", 0)
            .await
            .map_err(|e| SshError::Channel(format!("direct-tcpip tunnel failed: {e}")))?;
        Ok(channel.into_stream())
    }
}

/// Event emitted by a non-PTY [`StdioProcess`] (e.g. an ACP JSON-RPC agent).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StdioEvent {
    /// One stdout line (without trailing newline).
    StdoutLine(String),
    /// One stderr line (without trailing newline).
    StderrLine(String),
    /// Remote process exited or closed.
    Closed(Option<i32>),
}

/// Handle to a running non-PTY remote process communicating over line-oriented stdio.
pub struct StdioProcess {
    write_half: russh::ChannelWriteHalf<client::Msg>,
    events: Mutex<Option<mpsc::UnboundedReceiver<StdioEvent>>>,
}

impl StdioProcess {
    /// Take ownership of the line event receiver (can only be called once).
    pub fn take_events(&self) -> Option<mpsc::UnboundedReceiver<StdioEvent>> {
        self.events.lock().ok().and_then(|mut g| g.take())
    }

    /// Write one line to the process's stdin (appending `\n` if not already present).
    pub async fn write_line(&self, line: &str) -> Result<(), SshError> {
        let mut bytes = line.as_bytes().to_vec();
        if !bytes.ends_with(b"\n") {
            bytes.push(b'\n');
        }
        self.write_half.data_bytes(bytes).await.map_err(|e| SshError::Channel(e.to_string()))
    }

    /// Close stdin and shut down the remote process channel.
    pub async fn close(&self) -> Result<(), SshError> {
        let _ = self.write_half.eof().await;
        self.write_half.close().await.map_err(|e| SshError::Channel(e.to_string()))
    }
}

/// Output chunk emitted by an active [`PtyShell`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalChunk {
    /// Raw terminal bytes (stdout/stderr).
    Data(Vec<u8>),
    /// Shell exited or closed.
    Closed(Option<i32>),
}

/// Interactive remote PTY shell handle.
pub struct PtyShell {
    write_half: russh::ChannelWriteHalf<client::Msg>,
    output: Mutex<Option<mpsc::UnboundedReceiver<TerminalChunk>>>,
}

impl PtyShell {
    /// Take ownership of the streamed output receiver (can only be called once).
    pub fn take_output(&self) -> Option<mpsc::UnboundedReceiver<TerminalChunk>> {
        self.output.lock().ok().and_then(|mut g| g.take())
    }

    /// Forward raw bytes (e.g. keystrokes) to the remote shell.
    pub async fn write(&self, data: &[u8]) -> Result<(), SshError> {
        self.write_half.data_bytes(data.to_vec()).await.map_err(|e| SshError::Channel(e.to_string()))
    }

    /// Notify the remote PTY of a terminal resize.
    pub async fn resize(&self, cols: u32, rows: u32) -> Result<(), SshError> {
        self.write_half
            .window_change(cols.max(20), rows.max(5), 0, 0)
            .await
            .map_err(|e| SshError::Channel(e.to_string()))
    }

    /// Close the remote shell channel.
    pub async fn close(&self) -> Result<(), SshError> {
        let _ = self.write_half.eof().await;
        self.write_half.close().await.map_err(|e| SshError::Channel(e.to_string()))
    }
}

fn normalize_posix_dir(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed == "." {
        return ".".to_owned();
    }
    if trimmed == "/" {
        return "/".to_owned();
    }
    trimmed.trim_end_matches('/').to_owned()
}

fn join_posix(dir: &str, name: &str) -> String {
    if dir == "/" {
        format!("/{name}")
    } else if dir == "." {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posix_path_helpers() {
        assert_eq!(normalize_posix_dir(""), ".");
        assert_eq!(normalize_posix_dir("/"), "/");
        assert_eq!(normalize_posix_dir("/home/aniket/"), "/home/aniket");
        assert_eq!(join_posix("/", "etc"), "/etc");
        assert_eq!(join_posix("/home/aniket", "notes.txt"), "/home/aniket/notes.txt");
        assert_eq!(join_posix(".", "foo"), "foo");
    }
}
