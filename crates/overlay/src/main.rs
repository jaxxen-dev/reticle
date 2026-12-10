/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

mod overlay;

use std::fmt::Write as _;
use std::io::{self, IsTerminal, Write as _};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{self, ExitCode};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use clap::{Args, Parser, Subcommand};
use reticle_core::instance::{self, Running};
use reticle_core::placement::Placement;
use reticle_core::raster::Parity;
use reticle_core::{Crosshair, paths, presets};

use crate::overlay::{Options, Source};

/// A pixel-perfect crosshair overlay for Hyprland and other wlr-layer-shell compositors.
///
/// Without a subcommand, reticle shows the crosshair until it is stopped. The active crosshair
/// lives in `$XDG_DATA_HOME/reticle/crosshair.kdl` and is reloaded whenever it changes.
#[derive(Parser)]
#[command(version, args_conflicts_with_subcommands = true)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,

    #[command(flatten)]
    show: ShowArgs,
}

#[derive(Subcommand)]
enum Command {
    /// Hide or show the running overlay, or start one if none is running
    Toggle(ShowArgs),
    /// Stop the running overlay
    Stop,
    /// Open the pixel editor; the options apply to the overlay it starts
    Edit(Placement),
    /// List the built-in presets
    Presets,
    /// Make a preset or a crosshair file the active crosshair
    Use {
        /// A preset name from `reticle presets`, or a path to a crosshair file
        crosshair: String,
    },
}

#[derive(Args, Clone, Default)]
struct ShowArgs {
    /// Show this preset or crosshair file instead of the active crosshair
    #[arg(short, long, value_name = "PRESET|FILE")]
    crosshair: Option<String>,

    #[command(flatten)]
    placement: Placement,
}

fn resolve(name: &str) -> Result<Source> {
    if let Some(crosshair) = presets::get(name) {
        return Ok(Source::Preset(crosshair));
    }
    let path = PathBuf::from(name);
    let kdl = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("kdl"));
    if kdl || name.contains('/') || path.exists() {
        return Ok(Source::File(path));
    }
    bail!("{name:?} is neither a preset nor a file; see `reticle presets`")
}

fn options(args: ShowArgs) -> Result<Options> {
    let source = match &args.crosshair {
        Some(name) => resolve(name)?,
        None => Source::Active,
    };
    Ok(Options {
        position: args.placement.position(),
        output: args.placement.output,
        source,
    })
}

fn sibling(name: &str) -> PathBuf {
    std::env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name(name))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from(name))
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        None => overlay::run(options(cli.show)?),
        Some(Command::Toggle(args)) => match Running::find()? {
            Some(running) => running
                .signal(instance::TOGGLE)
                .context("could not signal the running overlay"),
            None => overlay::run(options(args)?),
        },
        Some(Command::Stop) => {
            match Running::find()? {
                Some(running) => running.stop(Duration::from_secs(2))?,
                None => eprintln!("reticle is not running"),
            }
            Ok(())
        }
        Some(Command::Edit(placement)) => {
            let editor = sibling("reticle-editor");
            Err(
                anyhow!(process::Command::new(&editor).args(placement.args()).exec())
                    .context(format!("could not start {}", editor.display())),
            )
        }
        Some(Command::Presets) => {
            let mut out = String::new();
            for preset in presets::PRESETS {
                let c = preset.crosshair();
                let default = if preset.id == presets::DEFAULT {
                    "  (default)"
                } else {
                    ""
                };
                let _ = writeln!(
                    out,
                    "{:<16} {:<18} {:>3}x{:<3} {:<5}{default}",
                    preset.id,
                    c.name,
                    c.width(),
                    c.height(),
                    Parity::of(&c).label()
                );
            }
            if io::stdout().is_terminal() {
                out.push('\n');
                for parity in [Parity::Odd, Parity::Even] {
                    let _ = writeln!(out, "{}: {}", parity.label(), parity.advice());
                }
            }
            match io::stdout().write_all(out.as_bytes()) {
                Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(e.into()),
                _ => Ok(()),
            }
        }
        Some(Command::Use { crosshair }) => {
            let crosshair = match resolve(&crosshair)? {
                Source::Preset(c) => c,
                Source::File(path) => load(&path)?,
                Source::Active => unreachable!("resolve never returns the active crosshair"),
            };
            let path = paths::active_crosshair().context("could not find the active crosshair")?;
            crosshair
                .save(&path)
                .with_context(|| format!("could not write {}", path.display()))?;
            println!("{} is now the active crosshair", crosshair.name);
            Ok(())
        }
    }
}

fn load(path: &Path) -> Result<Crosshair> {
    Crosshair::load(path).map_err(|e| anyhow!("{}: {e}", path.display()))
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("reticle: {e:#}");
            ExitCode::FAILURE
        }
    }
}
