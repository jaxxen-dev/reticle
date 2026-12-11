/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

//! Starting and stopping the overlay from the editor.

use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use reticle_core::instance::Running;

pub struct Overlay {
    args: Vec<String>,
    running: bool,
    child: Option<Child>,
}

fn overlay_binary() -> PathBuf {
    if let Some(path) = option_env!("RETICLE_OVERLAY") {
        return PathBuf::from(path);
    }
    std::env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name("reticle"))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("reticle"))
}

impl Overlay {
    /// Starts the overlay with these arguments.
    pub fn new(args: Vec<String>) -> Self {
        Overlay {
            args,
            running: false,
            child: None,
        }
    }

    pub fn running(&self) -> bool {
        self.running
    }

    /// Refreshes whether an overlay runs on this display, and reaps one we started that quit.
    pub fn poll(&mut self) {
        if let Some(child) = &mut self.child
            && !matches!(child.try_wait(), Ok(None))
        {
            self.child = None;
        }
        self.running = matches!(Running::find(), Ok(Some(_)));
    }

    pub fn start(&mut self) -> Result<(), String> {
        self.poll();
        if self.running {
            return Ok(());
        }
        let binary = overlay_binary();
        let mut child = Command::new(&binary)
            .args(&self.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .map_err(|e| format!("Could not start {}: {e}", binary.display()))?;

        let deadline = Instant::now() + Duration::from_millis(400);
        while Instant::now() < deadline {
            if let Ok(Some(status)) = child.try_wait() {
                let mut stderr = String::new();
                if let Some(mut pipe) = child.stderr.take() {
                    let _ = pipe.read_to_string(&mut stderr);
                }
                let reason = stderr.trim().trim_start_matches("reticle: ");
                return Err(if reason.is_empty() {
                    format!("The overlay quit right away ({status})")
                } else {
                    format!("The overlay quit right away: {reason}")
                });
            }
            thread::sleep(Duration::from_millis(20));
        }

        if let Some(mut pipe) = child.stderr.take() {
            thread::spawn(move || io::copy(&mut pipe, &mut io::sink()));
        }
        self.child = Some(child);
        self.running = true;
        Ok(())
    }

    pub fn stop(&mut self) -> Result<(), String> {
        let result = match Running::find() {
            Ok(Some(running)) => running
                .stop(Duration::from_secs(2))
                .map_err(|e| format!("Could not stop the overlay: {e}")),
            Ok(None) => Ok(()),
            Err(e) => Err(format!("Could not find the overlay: {e}")),
        };
        self.poll();
        result
    }
}
