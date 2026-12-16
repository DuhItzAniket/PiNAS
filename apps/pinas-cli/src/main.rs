//! `pinas`: headless PiNAS CLI.
//!
//! Phase 0 exposes the embedded board and recipe catalog. Phase 1 adds
//! `add`, `list`, `connect`, `exec` and `shell`.

use clap::{Parser, Subcommand};
use pinas_core::Catalog;
use pinas_core::protocol::{Capability, Support};
use pinas_core::recipes::Compatibility;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "pinas",
    version,
    about = "PiNAS: control your Raspberry Pi without the command-line hassle"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List known boards and their capabilities.
    Boards,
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
}

fn main() -> ExitCode {
    let cli = Cli::parse();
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
            ExitCode::SUCCESS
        }
        Command::Identify { model } => match cat.boards().identify(&model) {
            Some(b) => {
                println!("{} ({})", b.name, b.id);
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("Unknown board: {model:?}. PiNAS will fall back to generic capability probing.");
                ExitCode::FAILURE
            }
        },
        Command::Recipes { board } => {
            let board = match board.as_deref().map(|id| cat.boards().get(id).ok_or(id)) {
                Some(Err(id)) => {
                    eprintln!("Unknown board id `{id}`. Run `pinas boards`.");
                    return ExitCode::FAILURE;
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
            ExitCode::SUCCESS
        }
        Command::Recipe { id, script } => {
            let Some(r) = cat.recipe(&id) else {
                eprintln!("Unknown recipe `{id}`. Run `pinas recipes`.");
                return ExitCode::FAILURE;
            };
            let m = &r.manifest;
            if let Some(step) = script {
                let Some((_, s)) = m.steps.iter().find(|(n, _)| *n == step) else {
                    eprintln!("Unknown step `{step}` (check | apply | verify | rollback)");
                    return ExitCode::FAILURE;
                };
                print!("{}", r.scripts.get(s.script.as_str()).copied().unwrap_or_default());
                return ExitCode::SUCCESS;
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
            ExitCode::SUCCESS
        }
    }
}

fn mark(s: Support) -> &'static str {
    match s {
        Support::Yes => "yes",
        Support::No => "-",
        Support::Depends => "maybe",
    }
}
