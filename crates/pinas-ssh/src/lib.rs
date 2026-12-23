//! PiNAS SSH/SFTP/PTY transport.
//!
//! Built on pure-Rust [`russh`] + [`russh_sftp`] (no OpenSSL or libssh2) so
//! desktop, Android, and iOS cross-compile cleanly.
//!
//! Security rules enforced here:
//! - Host keys are verified against trusted SHA256 fingerprints (`HostKeyPolicy`).
//! - Privileged scripts run as `sudo -S -p '' bash <file>` **without a PTY**,
//!   with the password written to stdin (a PTY would echo it into output).
//! - Every interpolated argument is single-quoted with [`shell_quote`].

pub mod client;
pub mod keys;

pub use client::{
    Auth, HostKeyPolicy, PtyShell, SshError, SshSession, StdioEvent, StdioProcess, TerminalChunk,
    probe_host_key,
};
pub use keys::{GeneratedKeypair, generate_ed25519_keypair};

use pinas_protocol::Endpoint;

/// Where and as whom to connect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshTarget {
    /// Endpoint (host + port).
    pub endpoint: Endpoint,
    /// Login user.
    pub username: String,
}

/// POSIX single-quote a string so it is passed to the remote shell verbatim.
pub fn shell_quote(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:@%+,".contains(c)) {
        return s.to_owned();
    }
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Remote path for a job's temporary script.
pub fn job_script_path(job_id: &str) -> String {
    format!("/tmp/pinas-{}.sh", job_id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', ""))
}

/// Command line to run an uploaded script as root. The sudo password must be
/// written to the channel's stdin followed by EOF; **do not request a PTY**.
pub fn sudo_script_command(script_path: &str) -> String {
    format!("sudo -S -p '' bash {}", shell_quote(script_path))
}

/// Command line to run an uploaded script as root without prompting (fails fast
/// if `NOPASSWD` is not configured instead of hanging on stdin).
pub fn sudo_noninteractive_command(script_path: &str) -> String {
    format!("sudo -n bash {}", shell_quote(script_path))
}

/// Command line to run an uploaded script as the login user.
pub fn user_script_command(script_path: &str) -> String {
    format!("bash {}", shell_quote(script_path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting() {
        assert_eq!(shell_quote("plain-path/x.sh"), "plain-path/x.sh");
        assert_eq!(shell_quote("Aniket's Samsung"), r"'Aniket'\''s Samsung'");
        assert_eq!(shell_quote(""), "''");
        assert_eq!(shell_quote("a;rm -rf /"), "'a;rm -rf /'");
        assert_eq!(shell_quote("$(id)"), "'$(id)'");
    }

    #[test]
    fn sudo_command_has_no_prompt_and_quotes() {
        let p = job_script_path("3f1c-9a;evil");
        assert_eq!(p, "/tmp/pinas-3f1c-9aevil.sh");
        assert_eq!(sudo_script_command(&p), "sudo -S -p '' bash /tmp/pinas-3f1c-9aevil.sh");
        assert_eq!(user_script_command("/tmp/a b.sh"), "bash '/tmp/a b.sh'");
    }
}
