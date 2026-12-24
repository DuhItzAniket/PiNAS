//! `pinas`: headless PiNAS CLI sharing 100% of core behavior with the GUI.

use anyhow::{Context, bail};
use clap::{Parser, Subcommand, ValueEnum};
use pinas_core::discovery::DiscoverOptions;
use pinas_core::protocol::{
    AddDeviceRequest, AgentChatMessage, AgentChatRequest, AgentTransportKind, Capability, ConnectionState,
    Endpoint, EndpointKind, LogQuery, MountRequest, PairingImportRequest, PowerAction, PreconfigOptions,
    RecipeAction, RecipeRunRequest, SaveAgentProfileRequest, ServiceAction, Support,
};
use pinas_core::recipes::Compatibility;
use pinas_core::ssh::TerminalChunk;
use pinas_core::store::{MemoryVault, SecretVault, Store, default_vault};
use pinas_core::{Catalog, PiNasCore};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Parser)]
#[command(
    name = "pinas",
    version,
    about = "PiNAS: control your Raspberry Pi without the command-line hassle"
)]
struct Cli {
    /// Custom SQLite database path (defaults to the OS app data directory).
    #[arg(long, global = true)]
    db: Option<PathBuf>,
    /// Use an in-memory secret vault instead of the OS keychain (for isolated testing).
    #[arg(long, global = true)]
    ephemeral: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
enum KindArg {
    Usb,
    Lan,
    Ap,
}

impl From<KindArg> for EndpointKind {
    fn from(v: KindArg) -> Self {
        match v {
            KindArg::Usb => EndpointKind::Usb,
            KindArg::Lan => EndpointKind::Lan,
            KindArg::Ap => EndpointKind::Ap,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum ServiceActionArg {
    Start,
    Stop,
    Restart,
    Enable,
    Disable,
}

impl From<ServiceActionArg> for ServiceAction {
    fn from(v: ServiceActionArg) -> Self {
        match v {
            ServiceActionArg::Start => ServiceAction::Start,
            ServiceActionArg::Stop => ServiceAction::Stop,
            ServiceActionArg::Restart => ServiceAction::Restart,
            ServiceActionArg::Enable => ServiceAction::Enable,
            ServiceActionArg::Disable => ServiceAction::Disable,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum PowerActionArg {
    Reboot,
    Shutdown,
}

impl From<PowerActionArg> for PowerAction {
    fn from(v: PowerActionArg) -> Self {
        match v {
            PowerActionArg::Reboot => PowerAction::Reboot,
            PowerActionArg::Shutdown => PowerAction::Shutdown,
        }
    }
}

#[derive(Subcommand)]
enum FilesAction {
    /// List entries in a remote directory.
    Ls {
        /// Remote directory path.
        #[arg(default_value = ".")]
        path: String,
    },
    /// Create a remote directory.
    Mkdir {
        /// Remote directory path.
        path: String,
    },
    /// Remove a remote file or empty directory.
    Rm {
        /// Remote path.
        path: String,
        /// Treat target as a directory.
        #[arg(long)]
        dir: bool,
    },
    /// Download a remote file to a local path.
    Get {
        /// Remote file path.
        remote: String,
        /// Local destination path.
        local: String,
    },
    /// Upload a local file to a remote path.
    Put {
        /// Local source file path.
        local: String,
        /// Remote destination path.
        remote: String,
    },
}

#[derive(Subcommand)]
enum Command {
    /// List known boards and their capabilities.
    Boards,
    /// List pluggable AI agent presets supported by PiNAS.
    Agents,
    /// Identify a board from a /proc/device-tree/model string.
    Identify {
        /// e.g. "Raspberry Pi Zero 2 W Rev 1.0"
        model: String,
    },
    /// List built-in recipes, optionally with compatibility for a board.
    Recipes {
        /// Board id (see `pinas boards`).
        #[arg(long)]
        board: Option<String>,
    },
    /// Show a recipe's details, or print one of its scripts.
    Recipe {
        /// Recipe id.
        id: String,
        /// Print a lifecycle script: check | apply | verify | rollback.
        #[arg(long)]
        script: Option<String>,
    },
    /// Discover reachable Raspberry Pis (USB gadget, mDNS, hostname, optional /24 sweep).
    Discover {
        /// Optional hostname or IP to probe explicitly (e.g. RP).
        #[arg(long)]
        host: Option<String>,
        /// Optional /24 prefix to sweep (e.g. 192.168.1).
        #[arg(long)]
        subnet: Option<String>,
    },
    /// Onboard a Raspberry Pi, swap password for a per-device SSH key, and save it.
    Add {
        /// Display name for this device.
        #[arg(long)]
        name: String,
        /// Hostname or IP address.
        #[arg(long)]
        host: String,
        /// SSH login username.
        #[arg(long)]
        user: String,
        /// SSH port.
        #[arg(long, default_value_t = 22)]
        port: u16,
        /// Connection type.
        #[arg(long, value_enum, default_value_t = KindArg::Lan)]
        kind: KindArg,
        /// Optional board id (auto-detected from the Pi during onboarding if omitted).
        #[arg(long)]
        board: Option<String>,
        /// Initial SSH password (prefer --password-stdin in scripts).
        #[arg(long)]
        password: Option<String>,
        /// Read password from stdin.
        #[arg(long)]
        password_stdin: bool,
        /// Store the password in the OS vault so sudo actions work without prompting.
        #[arg(long)]
        save_sudo: bool,
        /// Automatically trust the probed SSH host key fingerprint (non-interactive).
        #[arg(long)]
        trust_host_key: bool,
    },
    /// List saved devices.
    List,
    /// Add another access endpoint (e.g. USB 10.55.0.1) to an existing device.
    AddEndpoint {
        /// Device name, hostname, or UUID.
        device: String,
        /// Hostname or IP address.
        #[arg(long)]
        host: String,
        /// SSH port.
        #[arg(long, default_value_t = 22)]
        port: u16,
        /// Connection type.
        #[arg(long, value_enum)]
        kind: KindArg,
        /// Priority (lower is tried first).
        #[arg(long)]
        priority: i32,
    },
    /// Connect to a saved device and refresh its hardware/OS inventory.
    Connect {
        /// Device name, hostname, or UUID.
        device: String,
    },
    /// Run a command on a saved device (with automatic endpoint failover).
    Exec {
        /// Device name, hostname, or UUID.
        device: String,
        /// Run as root via SFTP script upload + sudo -S (no PTY).
        #[arg(long)]
        sudo: bool,
        /// Command to execute.
        #[arg(trailing_var_arg = true, required = true)]
        command: Vec<String>,
    },
    /// Open an interactive PTY shell to a saved device.
    Shell {
        /// Device name, hostname, or UUID.
        device: String,
    },
    /// Read a live telemetry snapshot (CPU, temp, throttling, RAM, disks).
    Telemetry {
        /// Device name, hostname, or UUID.
        device: String,
    },
    /// List systemd services on a saved device.
    Services {
        /// Device name, hostname, or UUID.
        device: String,
    },
    /// Control a systemd service on a saved device.
    Service {
        /// Device name, hostname, or UUID.
        device: String,
        /// Action to perform.
        #[arg(value_enum)]
        action: ServiceActionArg,
        /// Unit name (e.g. ssh.service).
        unit: String,
    },
    /// Query journald logs on a saved device.
    Logs {
        /// Device name, hostname, or UUID.
        device: String,
        /// Optional systemd unit filter.
        #[arg(long)]
        unit: Option<String>,
        /// Optional syslog priority (emerg..debug).
        #[arg(long)]
        priority: Option<String>,
        /// Optional time window (e.g. "boot", "1 hour ago").
        #[arg(long)]
        since: Option<String>,
        /// Maximum number of lines.
        #[arg(long, default_value_t = 100)]
        lines: u32,
    },
    /// Reboot or shut down a saved device.
    Power {
        /// Device name, hostname, or UUID.
        device: String,
        /// Power action.
        #[arg(value_enum)]
        action: PowerActionArg,
    },
    /// Browse and transfer files over SFTP.
    Files {
        /// Device name, hostname, or UUID.
        device: String,
        /// SFTP operation.
        #[command(subcommand)]
        action: FilesAction,
    },
    /// Check whether a recipe is currently applied on a device.
    RecipeCheck {
        /// Device name, hostname, or UUID.
        device: String,
        /// Recipe id.
        recipe_id: String,
    },
    /// Apply a recipe to a device (with snapshot + auto-rollback watchdog on high-risk recipes).
    RecipeApply {
        /// Device name, hostname, or UUID.
        device: String,
        /// Recipe id.
        recipe_id: String,
        /// Parameters formatted as key=value.
        #[arg(long = "param")]
        params: Vec<String>,
    },
    /// Roll back a recipe on a device.
    RecipeRollback {
        /// Device name, hostname, or UUID.
        device: String,
        /// Recipe id.
        recipe_id: String,
    },
    /// Show interfaces, USB gadget, Wi-Fi profiles, and hotspot summary.
    Network {
        /// Device name, hostname, or UUID.
        device: String,
    },
    /// Scan visible Wi-Fi networks around the Pi.
    WifiScan {
        /// Device name, hostname, or UUID.
        device: String,
    },
    /// List saved AI agent profiles for a device.
    AgentProfiles {
        /// Device name, hostname, or UUID.
        device: String,
    },
    /// Save an AI agent profile for a device (built from a preset).
    AgentAdd {
        /// Device name, hostname, or UUID.
        device: String,
        /// Preset id (`zeroclaw`, `generic-acp`, `ollama`, `openai-compatible`, `custom-cli`).
        #[arg(long)]
        preset: String,
        /// Display name.
        #[arg(long)]
        name: String,
        /// Override command (for ACP / interactive CLI presets).
        #[arg(long)]
        command: Option<String>,
        /// Override endpoint URL (for OpenAI-compatible HTTP presets).
        #[arg(long)]
        endpoint: Option<String>,
        /// Default model name.
        #[arg(long)]
        model: Option<String>,
        /// Tunnel HTTP requests through SSH `direct-tcpip`.
        #[arg(long)]
        ssh_tunnel: bool,
        /// Mark as default agent for this device.
        #[arg(long)]
        default: bool,
    },
    /// Probe connectivity and version of a device's AI agent profile (or preset id).
    AgentProbe {
        /// Device name, hostname, or UUID.
        device: String,
        /// Saved profile id or preset id (defaults to `zeroclaw`).
        profile_id: Option<String>,
    },
    /// Send a single chat message to a device's AI agent.
    Chat {
        /// Device name, hostname, or UUID.
        device: String,
        /// Profile id or preset id (defaults to device default or `zeroclaw`).
        #[arg(long)]
        profile: Option<String>,
        /// Prompt message.
        #[arg(trailing_var_arg = true, required = true)]
        prompt: Vec<String>,
    },
    /// Show disks, partitions, Samba shares, and NFS exports.
    Storage {
        /// Device name, hostname, or UUID.
        device: String,
    },
    /// Run a SMART health check on an external drive (e.g. /dev/sda).
    Smart {
        /// Device name, hostname, or UUID.
        device: String,
        /// Whole-disk path (e.g. /dev/sda).
        disk: String,
    },
    /// Mount a partition by UUID (optionally persisting in /etc/fstab with nofail).
    Mount {
        /// Device name, hostname, or UUID.
        device: String,
        /// Partition UUID.
        #[arg(long)]
        uuid: String,
        /// Target mount point under /mnt/, /srv/, or /media/.
        #[arg(long)]
        target: String,
        /// Filesystem type (default: auto).
        #[arg(long, default_value = "auto")]
        fstype: String,
        /// Persist in /etc/fstab with nofail.
        #[arg(long)]
        fstab: bool,
    },
    /// Unmount a non-system mount point.
    Unmount {
        /// Device name, hostname, or UUID.
        device: String,
        /// Mount point to unmount.
        mountpoint: String,
        /// Also remove matching entry from /etc/fstab.
        #[arg(long)]
        remove_fstab: bool,
    },
    /// Fetch the official Raspberry Pi OS catalog (with offline fallback).
    FlashCatalog {
        /// Optional board id (e.g. pi-zero-2-w).
        #[arg(long)]
        board: Option<String>,
    },
    /// List removable SD/USB drives eligible for flashing (never shows system disks).
    FlashDisks,
    /// Write cloud-init pre-configuration files into a mounted FAT boot partition.
    FlashPreconfig {
        /// Mounted boot partition directory (e.g. E:\ or /media/bootfs).
        #[arg(long)]
        boot_dir: String,
        /// Initial hostname.
        #[arg(long)]
        hostname: String,
        /// Initial username.
        #[arg(long)]
        user: String,
        /// Optional initial password.
        #[arg(long)]
        password: Option<String>,
        /// Optional Wi-Fi SSID.
        #[arg(long)]
        wifi_ssid: Option<String>,
        /// Optional Wi-Fi password.
        #[arg(long)]
        wifi_password: Option<String>,
        /// Optional 2-letter ISO Wi-Fi country code (e.g. IN, US).
        #[arg(long)]
        wifi_country: Option<String>,
        /// Enable USB cable gadget networking (`dtoverlay=dwc2,dr_mode=peripheral`).
        #[arg(long)]
        usb_gadget: bool,
    },
    /// Export a saved device as an encrypted, short-lived pairing code + 6-digit PIN.
    PairExport {
        /// Device name, hostname, or UUID.
        device: String,
        /// Lifetime in seconds (clamped to 60..=900).
        #[arg(long, default_value_t = 300)]
        ttl: u64,
    },
    /// Import a paired device using a `pinas-pair://v1/...` token and 6-digit PIN.
    PairImport {
        /// Encrypted pairing token (`pinas-pair://v1/...`).
        #[arg(long)]
        token: String,
        /// 6-digit PIN shown by the exporting device.
        #[arg(long)]
        pin: String,
    },
    /// Remove a saved device and delete its stored secrets.
    Remove {
        /// Device name, hostname, or UUID.
        device: String,
    },
}

fn main() -> ExitCode {
    std::thread::Builder::new()
        .name("pinas-main".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .thread_stack_size(8 * 1024 * 1024)
                .build()
                .expect("tokio runtime");
            let cli = Cli::parse();
            match rt.block_on(Box::pin(run(cli))) {
                Ok(code) => code,
                Err(err) => {
                    eprintln!("Error: {err}");
                    ExitCode::FAILURE
                }
            }
        })
        .expect("spawn main thread")
        .join()
        .unwrap_or(ExitCode::FAILURE)
}

async fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    let cat = Catalog::builtin();
    match cli.command {
        Command::Boards => {
            println!(
                "{:<14} {:<36} {:<16} {:^6} {:^6} {:^7} {:^6} {:^8}",
                "ID", "NAME", "ARCH", "USB", "WIFI", "WIFI+AP", "ETH", "VERIFIED"
            );
            for b in cat.boards().all() {
                let arch: Vec<_> = b.arch.iter().map(|a| a.as_str()).collect();
                println!(
                    "{:<14} {:<36} {:<16} {:^6} {:^6} {:^7} {:^6} {:^8}",
                    b.id,
                    b.name,
                    arch.join(","),
                    mark(b.supports(Capability::UsbGadget)),
                    mark(b.supports(Capability::Wifi)),
                    mark(b.supports(Capability::WifiConcurrentAp)),
                    mark(b.supports(Capability::Ethernet)),
                    if b.verified { "yes" } else { "" }
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Agents => {
            println!("{:<18} {:<24} {:<18} {:>8}", "ID", "NAME", "TRANSPORT", "MIN RAM");
            for p in pinas_core::agent::builtin_presets() {
                let tr = match p.transport {
                    AgentTransportKind::AcpStdio => "acp_stdio",
                    AgentTransportKind::OpenAiHttp => "openai_http",
                    AgentTransportKind::InteractiveCli => "interactive_cli",
                };
                println!("{:<18} {:<24} {:<18} {:>5} MB", p.id, p.name, tr, p.min_ram_mb);
                println!("  {}", p.summary);
                if let Some(cmd) = p.default_command {
                    println!("  default command:  {cmd}");
                }
                if let Some(ep) = p.default_endpoint {
                    println!("  default endpoint: {ep}");
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Identify { model } => match cat.boards().identify(&model) {
            Some(b) => {
                println!("{} ({})", b.name, b.id);
                Ok(ExitCode::SUCCESS)
            }
            None => {
                eprintln!("Unknown board: {model:?}. PiNAS will fall back to generic capability probing.");
                Ok(ExitCode::FAILURE)
            }
        },
        Command::Recipes { board } => {
            let board = match board.as_deref().map(|id| cat.boards().get(id).ok_or(id)) {
                Some(Err(id)) => {
                    eprintln!("Unknown board id `{id}`. Run `pinas boards`.");
                    return Ok(ExitCode::FAILURE);
                }
                Some(Ok(b)) => Some(b),
                None => None,
            };
            for r in cat.recipes() {
                let m = &r.manifest.recipe;
                let compat = board.map(|b| pinas_core::recipes::check_board(&r.manifest, b));
                let tag = match &compat {
                    None => String::new(),
                    Some(Compatibility::Compatible) => " [compatible]".into(),
                    Some(Compatibility::Uncertain(w)) => format!(" [maybe: {}]", w.join("; ")),
                    Some(Compatibility::Incompatible(w)) => format!(" [no: {}]", w.join("; ")),
                };
                println!("{:<22} v{:<7} {}{}", m.id, m.version, m.name, tag);
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Recipe { id, script } => {
            let Some(r) = cat.recipe(&id) else {
                eprintln!("Unknown recipe `{id}`. Run `pinas recipes`.");
                return Ok(ExitCode::FAILURE);
            };
            let m = &r.manifest;
            if let Some(step) = script {
                let Some((_, s)) = m.steps.iter().find(|(n, _)| *n == step) else {
                    eprintln!("Unknown step `{step}` (check | apply | verify | rollback)");
                    return Ok(ExitCode::FAILURE);
                };
                print!("{}", r.scripts.get(s.script.as_str()).copied().unwrap_or_default());
                return Ok(ExitCode::SUCCESS);
            }
            println!("{} ({} v{})", m.recipe.name, m.recipe.id, m.recipe.version);
            println!("  {}", m.recipe.summary);
            println!(
                "  category: {:?} | reboot: {:?} | connection risk: {:?}",
                m.recipe.category, m.recipe.reboot, m.recipe.connection_risk
            );
            if !m.requires.capabilities.is_empty() {
                let caps: Vec<_> = m.requires.capabilities.iter().map(|c| c.as_str()).collect();
                println!("  requires: {}", caps.join(", "));
            }
            if !m.params.is_empty() {
                println!("  parameters:");
                for (name, p) in &m.params {
                    let default = p.default.as_ref().map(|d| format!(" (default: {d})")).unwrap_or_default();
                    println!(
                        "    {name:<16} {:<10} {}{default}",
                        format!("{:?}", p.kind).to_lowercase(),
                        p.label
                    );
                }
            }
            println!("  steps:");
            for (name, s) in m.steps.iter() {
                println!("    {name:<9} {} (as {:?})", s.script, s.run_as);
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Discover { host, subnet } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let found = core
                .discover_devices(DiscoverOptions {
                    hostname: host,
                    mdns_duration: Duration::from_millis(1200),
                    tcp_timeout: Duration::from_millis(600),
                    subnet_prefix: subnet,
                })
                .await;
            if found.is_empty() {
                println!("No reachable SSH devices found.");
            } else {
                println!("{:<12} {:<22} {:<6} {:<12} NAME", "KIND", "HOST", "PORT", "SOURCE");
                for c in found {
                    println!(
                        "{:<12} {:<22} {:<6} {:<12} {}",
                        format!("{:?}", c.kind).to_lowercase(),
                        c.host,
                        c.port,
                        c.source,
                        c.name.as_deref().unwrap_or("-")
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Add {
            name,
            host,
            user,
            port,
            kind,
            board,
            password,
            password_stdin,
            save_sudo,
            trust_host_key,
        } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let pw = if password_stdin {
                let mut line = String::new();
                std::io::stdin().lock().read_line(&mut line)?;
                line.trim_end_matches(['\r', '\n']).to_owned()
            } else if let Some(p) = password {
                p
            } else {
                bail!("Provide --password or --password-stdin to onboard this Pi.");
            };

            let probe = core.probe_host(&host, port).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            if !trust_host_key {
                print!(
                    "Host {}:{} presented {} key fingerprint:\n  {}\nTrust this Pi? [y/N]: ",
                    probe.host, probe.port, probe.algorithm, probe.sha256
                );
                std::io::stdout().flush()?;
                let mut ans = String::new();
                std::io::stdin().lock().read_line(&mut ans)?;
                if !matches!(ans.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                    bail!("Aborted: host key was not trusted.");
                }
            }

            let dev = core
                .onboard_device(AddDeviceRequest {
                    name,
                    board_id: board,
                    host,
                    port,
                    endpoint_kind: kind.into(),
                    username: user,
                    password: Some(pw),
                    save_sudo_password: save_sudo,
                    expected_host_key: Some(probe.sha256),
                })
                .await
                .map_err(|e| anyhow::anyhow!("{e}"))?;

            println!("Onboarded {} ({})", dev.name, dev.id.0);
            println!("  Board: {}", dev.board_name.as_deref().unwrap_or("Unknown"));
            println!("  OS:    {}", dev.os.as_deref().unwrap_or("-"));
            println!("  Key:   {}", dev.host_key.as_deref().unwrap_or("-"));
            Ok(ExitCode::SUCCESS)
        }
        Command::List => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let list = core.list_devices().map_err(|e| anyhow::anyhow!("{e}"))?;
            if list.is_empty() {
                println!("No saved devices. Run `pinas add` to add your Pi.");
                return Ok(ExitCode::SUCCESS);
            }
            for d in list {
                let eps: Vec<_> = d
                    .endpoints
                    .iter()
                    .map(|e| format!("{:?}:{}@p{}", e.kind, e.host, e.priority).to_lowercase())
                    .collect();
                println!(
                    "{:<16} {:<24} {:<16} [{}]",
                    d.name,
                    d.board_name.as_deref().unwrap_or("-"),
                    d.username,
                    eps.join(", ")
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::AddEndpoint { device, host, port, kind, priority } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let updated = core
                .add_endpoint(&d.id, Endpoint { kind: kind.into(), host, port, priority })
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("Endpoints for {}:", updated.name);
            for ep in updated.endpoints {
                println!("  [p{}] {:?} {}:{}", ep.priority, ep.kind, ep.host, ep.port);
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Connect { device } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let connected = core.connect_device(&d.id).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            let inv = core.collect_inventory(&d.id).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            if let ConnectionState::Connected { endpoint } = connected.state {
                println!(
                    "Connected to {} via {}:{} ({:?})",
                    connected.name, endpoint.host, endpoint.port, endpoint.kind
                );
            }
            println!(
                "  Board: {} | OS: {} | Kernel: {} | RAM: {} MiB | Disk avail: {:.1}/{:.1} GiB",
                inv.board_id.as_deref().unwrap_or("unknown"),
                inv.os_pretty.as_deref().unwrap_or("-"),
                inv.kernel,
                inv.ram_total_mb,
                inv.disk_root_avail_gb,
                inv.disk_root_total_gb
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Exec { device, sudo, command } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let cmd = command.join(" ");
            let out = if sudo {
                let script = format!("#!/bin/bash\nset -e\n{cmd}\n");
                core.exec_sudo(&d.id, &script, None).await.map_err(|e| anyhow::anyhow!("{e}"))?
            } else {
                core.exec(&d.id, &cmd).await.map_err(|e| anyhow::anyhow!("{e}"))?
            };
            print!("{}", out.stdout);
            eprint!("{}", out.stderr);
            Ok(if out.exit_code == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(u8::try_from(out.exit_code.clamp(1, 255)).unwrap_or(1))
            })
        }
        Command::Shell { device } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let (sid, shell) =
                core.open_terminal(&d.id, 100, 30).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            let mut rx = shell.take_output().context("shell output already taken")?;
            let mut stdin = tokio::io::stdin();
            let mut stdout = tokio::io::stdout();
            let mut buf = [0u8; 1024];
            loop {
                tokio::select! {
                    r = stdin.read(&mut buf) => {
                        match r {
                            Ok(0) => break,
                            Ok(n) => {
                                if shell.write(&buf[..n]).await.is_err() {
                                    break;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    ev = rx.recv() => {
                        match ev {
                            Some(TerminalChunk::Data(data)) => {
                                let _ = stdout.write_all(&data).await;
                                let _ = stdout.flush().await;
                            }
                            Some(TerminalChunk::Closed(_)) | None => break,
                        }
                    }
                }
            }
            let _ = core.terminal_close(&sid).await;
            Ok(ExitCode::SUCCESS)
        }
        Command::Telemetry { device } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let t = core.get_telemetry(&d.id).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("Telemetry for {} ({})", d.name, t.sampled_at);
            println!(
                "  CPU:    {:.1}% (load {:.2} {:.2} {:.2})",
                t.cpu_pct, t.load_1m, t.load_5m, t.load_15m
            );
            println!("  Temp:   {}", t.temp_c.map(|c| format!("{c:.1} °C")).unwrap_or_else(|| "n/a".into()));
            println!("  RAM:    {} / {} MiB", t.ram_used_mb, t.ram_total_mb);
            println!("  Swap:   {} / {} MiB", t.swap_used_mb, t.swap_total_mb);
            println!("  Uptime: {} s", t.uptime_secs);
            println!("  Net:    RX {} B / TX {} B", t.net_rx_bytes, t.net_tx_bytes);
            for disk in t.disks {
                println!(
                    "  Disk:   {} ({}) {:.1}/{:.1} GiB ({}%)",
                    disk.mount, disk.filesystem, disk.used_gb, disk.total_gb, disk.used_pct
                );
            }
            for w in t.throttle_flags.warnings {
                println!("  WARN:   {w}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Services { device } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let list = core.list_services(&d.id).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("{:<36} {:<10} {:<10} DESCRIPTION", "UNIT", "ACTIVE", "SUB");
            for s in list {
                println!("{:<36} {:<10} {:<10} {}", s.unit, s.active_state, s.sub_state, s.description);
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Service { device, action, unit } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let act: ServiceAction = action.into();
            core.control_service(&d.id, &unit, act).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("{} {} succeeded on {}.", act.as_str(), unit, d.name);
            Ok(ExitCode::SUCCESS)
        }
        Command::Logs { device, unit, priority, since, lines } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let out = core
                .fetch_logs(&d.id, &LogQuery { unit, priority, since, lines })
                .await
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            print!("{out}");
            Ok(ExitCode::SUCCESS)
        }
        Command::Power { device, action } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let act: PowerAction = action.into();
            core.power_action(&d.id, act).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            let label = match act {
                PowerAction::Reboot => "Reboot",
                PowerAction::Shutdown => "Shutdown",
            };
            println!("{label} scheduled on {}.", d.name);
            Ok(ExitCode::SUCCESS)
        }
        Command::Files { device, action } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            match action {
                FilesAction::Ls { path } => {
                    let entries = core.files_list(&d.id, &path).await.map_err(|e| anyhow::anyhow!("{e}"))?;
                    for e in entries {
                        let kind = if e.is_dir { "DIR " } else { "FILE" };
                        println!("{kind} {:>10}  {}", e.size, e.name);
                    }
                }
                FilesAction::Mkdir { path } => {
                    core.files_mkdir(&d.id, &path).await.map_err(|e| anyhow::anyhow!("{e}"))?;
                    println!("Created directory {path}");
                }
                FilesAction::Rm { path, dir } => {
                    core.files_delete(&d.id, &path, dir).await.map_err(|e| anyhow::anyhow!("{e}"))?;
                    println!("Removed {path}");
                }
                FilesAction::Get { remote, local } => {
                    let n = core
                        .files_download(&d.id, &remote, &local)
                        .await
                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                    println!("Downloaded {n} bytes to {local}");
                }
                FilesAction::Put { local, remote } => {
                    let n = core
                        .files_upload(&d.id, &local, &remote)
                        .await
                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                    println!("Uploaded {n} bytes to {remote}");
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::RecipeCheck { device, recipe_id } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let r = core.check_recipe(&d.id, &recipe_id).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("{}: {:?} {}", r.recipe_id, r.state, r.message);
            Ok(ExitCode::SUCCESS)
        }
        Command::RecipeApply { device, recipe_id, params } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let mut map = std::collections::BTreeMap::new();
            for kv in params {
                let (k, v) = kv.split_once('=').context("use --param key=value")?;
                map.insert(k.to_owned(), v.to_owned());
            }
            let out = core
                .run_recipe(&d.id, RecipeRunRequest { recipe_id, action: RecipeAction::Apply, params: map })
                .await
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("{} (ok={}, rolled_back={})", out.summary, out.ok, out.rolled_back);
            for ev in out.events {
                println!("  {ev:?}");
            }
            Ok(if out.ok { ExitCode::SUCCESS } else { ExitCode::FAILURE })
        }
        Command::RecipeRollback { device, recipe_id } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let out = core
                .run_recipe(
                    &d.id,
                    RecipeRunRequest {
                        recipe_id,
                        action: RecipeAction::Rollback,
                        params: std::collections::BTreeMap::new(),
                    },
                )
                .await
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("{}", out.summary);
            Ok(if out.ok { ExitCode::SUCCESS } else { ExitCode::FAILURE })
        }
        Command::Network { device } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let net = core.network_overview(&d.id).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            println!(
                "USB gadget: {} ({})",
                if net.usb_gadget_up { "UP" } else { "DOWN" },
                net.usb_gadget_ip.as_deref().unwrap_or("-")
            );
            for i in net.interfaces {
                println!("  IF {:<10} {:<10} {}", i.name, i.state, i.ipv4.as_deref().unwrap_or("-"));
            }
            if let Some(ap) = net.hotspot {
                println!(
                    "Hotspot: {} on {} ({}, ch {:?}, {} clients, qr={})",
                    ap.ssid,
                    ap.interface,
                    ap.ip.as_deref().unwrap_or("-"),
                    ap.channel,
                    ap.clients.len(),
                    ap.qr_svg.is_some()
                );
            }
            for p in net.wifi_profiles {
                println!("  Wi-Fi profile: {} (active={})", p.name, p.active);
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::WifiScan { device } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let nets = core.wifi_scan(&d.id).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            if nets.is_empty() {
                println!("No Wi-Fi networks found.");
            } else {
                println!("{:<3} {:<30} {:>4} {:<14} FREQ", "USE", "SSID", "SIG", "SECURITY");
                for n in nets {
                    println!(
                        "{:<3} {:<30} {:>3}% {:<14} {}",
                        if n.in_use { "*" } else { "" },
                        n.ssid,
                        n.signal,
                        n.security,
                        n.freq
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::AgentProfiles { device } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let list = core.list_agent_profiles(&d.id).map_err(|e| anyhow::anyhow!("{e}"))?;
            if list.is_empty() {
                println!("No saved agent profiles for {}. Run `pinas agent-add`.", d.name);
            } else {
                for p in list {
                    let def = if p.is_default { " [default]" } else { "" };
                    println!("{}  {} ({:?}, preset={}){def}", p.id, p.name, p.transport, p.preset_id);
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::AgentAdd { device, preset, name, command, endpoint, model, ssh_tunnel, default } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let base = pinas_core::agent::preset_by_id(&preset)
                .with_context(|| format!("Unknown preset `{preset}`. Run `pinas agents`."))?;
            let saved = core
                .save_agent_profile(SaveAgentProfileRequest {
                    id: None,
                    device_id: d.id,
                    preset_id: base.id,
                    name,
                    transport: base.transport,
                    command: command.or(base.default_command),
                    endpoint: endpoint.or(base.default_endpoint),
                    model,
                    via_ssh_tunnel: ssh_tunnel,
                    api_key: None,
                    is_default: default,
                })
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("Saved agent profile {} ({}) on {}.", saved.name, saved.id, d.name);
            Ok(ExitCode::SUCCESS)
        }
        Command::AgentProbe { device, profile_id } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let pid = match profile_id {
                Some(p) => p,
                None => core
                    .list_agent_profiles(&d.id)
                    .ok()
                    .and_then(|v| v.into_iter().next().map(|p| p.id))
                    .unwrap_or_else(|| "zeroclaw".into()),
            };
            let res = core.agent_probe(&d.id, &pid).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            println!(
                "Agent probe ok={}: {} (name={:?}, version={:?})",
                res.ok, res.details, res.agent_name, res.agent_version
            );
            Ok(if res.ok { ExitCode::SUCCESS } else { ExitCode::FAILURE })
        }
        Command::Chat { device, profile, prompt } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let pid = match profile {
                Some(p) => p,
                None => core
                    .list_agent_profiles(&d.id)
                    .ok()
                    .and_then(|v| v.into_iter().next().map(|p| p.id))
                    .unwrap_or_else(|| "zeroclaw".into()),
            };
            let text = prompt.join(" ");
            let reply = core
                .agent_chat(
                    &d.id,
                    AgentChatRequest {
                        profile_id: pid,
                        session_id: None,
                        messages: vec![AgentChatMessage { role: "user".into(), content: text }],
                    },
                )
                .await
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("{}", reply.reply);
            Ok(ExitCode::SUCCESS)
        }
        Command::Storage { device } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let ov = core.storage_overview(&d.id).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            println!(
                "Samba: installed={} active={} wsdd2={} host_hint={}",
                ov.samba_installed, ov.samba_active, ov.wsdd_active, ov.smb_host_hint
            );
            for disk in ov.disks {
                let tag = if disk.is_system_disk { " [SYSTEM PROTECTED]" } else { "" };
                let gb = disk.size_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                println!("Disk {} ({:.1} GiB, {:?}){tag}", disk.path, gb, disk.transport);
                for p in disk.partitions {
                    println!(
                        "  Part {} ({}) uuid={} mount={}",
                        p.path,
                        p.fstype.as_deref().unwrap_or("-"),
                        p.uuid.as_deref().unwrap_or("-"),
                        p.mountpoint.as_deref().unwrap_or("-")
                    );
                }
            }
            for s in ov.shares {
                println!(
                    "Share {} -> {} (ro={}, guest={}, tm={})",
                    s.name, s.path, s.read_only, s.guest_ok, s.time_machine
                );
            }
            for e in ov.nfs_exports {
                println!("NFS: {e}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Smart { device, disk } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let sh = core.smart_health(&d.id, &disk).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("{}: {}", sh.device_path, sh.summary);
            if let Some(t) = sh.temperature_c {
                println!("  Temp: {t} °C");
            }
            if let Some(h) = sh.power_on_hours {
                println!("  Power-on hours: {h}");
            }
            if let Some(w) = sh.warning {
                println!("  Warning: {w}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Mount { device, uuid, target, fstype, fstab } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            core.mount_partition(
                &d.id,
                MountRequest {
                    uuid,
                    mountpoint: target.clone(),
                    fstype,
                    owner: Some(d.username),
                    persistent_fstab: fstab,
                },
            )
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("Mounted at {target}");
            Ok(ExitCode::SUCCESS)
        }
        Command::Unmount { device, mountpoint, remove_fstab } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            core.unmount_partition(&d.id, &mountpoint, remove_fstab)
                .await
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("Unmounted {mountpoint}");
            Ok(ExitCode::SUCCESS)
        }
        Command::FlashCatalog { board } => {
            let (entries, is_live) = PiNasCore::flash_os_catalog(board.as_deref()).await;
            println!("Source: {}", if is_live { "live official catalog" } else { "offline fallback" });
            for e in entries {
                let rec = if e.recommended { " [recommended]" } else { "" };
                println!("  {}{rec}", e.name);
                println!("    {}", e.url);
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::FlashDisks => {
            let disks = PiNasCore::flash_removable_disks().map_err(|e| anyhow::anyhow!("{e}"))?;
            if disks.is_empty() {
                println!("No removable SD/USB drives detected.");
            } else {
                for d in disks {
                    let gb = d.size_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                    println!("{:<8} {:<22} {:>6.1} GiB  [{}]  {}", d.id, d.path, gb, d.bus, d.name);
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::FlashPreconfig {
            boot_dir,
            hostname,
            user,
            password,
            wifi_ssid,
            wifi_password,
            wifi_country,
            usb_gadget,
        } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let out = core
                .flash_apply_preconfig(
                    &boot_dir,
                    &PreconfigOptions {
                        hostname,
                        username: user,
                        password,
                        ssh_public_key: None,
                        wifi_ssid,
                        wifi_password,
                        wifi_country,
                        timezone: "UTC".into(),
                        locale: "en_US.UTF-8".into(),
                        enable_usb_gadget: usb_gadget,
                        enable_hotspot: false,
                        hotspot_ssid: None,
                        hotspot_password: None,
                    },
                )
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("{}", out.summary);
            Ok(ExitCode::SUCCESS)
        }
        Command::PairExport { device, ttl } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            let exp = core.export_pairing(&d.id, ttl).map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("Device:  {}", exp.device_name);
            println!("Expires: {}s", exp.expires_in_secs);
            println!("PIN:     {}", exp.pin);
            println!("Token:   {}", exp.token);
            Ok(ExitCode::SUCCESS)
        }
        Command::PairImport { token, pin } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let dev = core
                .import_pairing(PairingImportRequest { token, pin })
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("Imported {} ({}@{}) [{}]", dev.name, dev.username, dev.hostname, dev.id.0);
            Ok(ExitCode::SUCCESS)
        }
        Command::Remove { device } => {
            let core = open_core(cli.db.as_deref(), cli.ephemeral)?;
            let d = core.resolve_device(&device).map_err(|e| anyhow::anyhow!("{e}"))?;
            if core.delete_device(&d.id).await.map_err(|e| anyhow::anyhow!("{e}"))? {
                println!("Removed {}.", d.name);
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn open_core(db_path: Option<&std::path::Path>, ephemeral: bool) -> anyhow::Result<PiNasCore> {
    let store = match db_path {
        Some(p) => Store::open(p).map_err(|e| anyhow::anyhow!("{e}"))?,
        None => Store::open_default().map_err(|e| anyhow::anyhow!("{e}"))?,
    };
    let vault: Arc<dyn SecretVault> =
        if ephemeral { Arc::new(MemoryVault::default()) } else { default_vault() };
    Ok(PiNasCore::with_store_and_vault(store, vault))
}

fn mark(s: Support) -> &'static str {
    match s {
        Support::Yes => "yes",
        Support::No => "-",
        Support::Depends => "maybe",
    }
}
