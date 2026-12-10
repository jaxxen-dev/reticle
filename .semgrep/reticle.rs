/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

fn signals(pid: Pid) {
    // ruleid: signals-only-through-the-lock
    kill_process(pid, Signal::TERM);
    // ruleid: signals-only-through-the-lock
    rustix::process::kill_process_group(pid, Signal::TERM);
    // ruleid: signals-only-through-the-lock
    libc::kill(-1, 15);
}

fn writes(path: &Path) {
    // ruleid: writes-only-through-atomic-save
    fs::write(path, "x");
    // ruleid: writes-only-through-atomic-save
    std::fs::rename(path, path);
    // ruleid: writes-only-through-atomic-save
    File::create(path);
    // ruleid: writes-only-through-atomic-save
    OpenOptions::new().write(true).open(path);
    // ok: writes-only-through-atomic-save
    fs::create_dir_all(path);
}

impl Crosshair {
    pub fn save(&self, path: &Path) -> io::Result<()> {
        // ok: writes-only-through-atomic-save
        let file = fs::File::create(path)?;
        // ok: deletes-only-saved-crosshairs
        fs::remove_file(path)
    }
}

fn open(path: &Path, write: bool) -> io::Result<File> {
    // ok: writes-only-through-atomic-save
    OpenOptions::new().read(true).open(path)
}

fn deletes(path: &Path) {
    // ruleid: deletes-only-saved-crosshairs
    fs::remove_file(path);
    // ruleid: deletes-only-saved-crosshairs
    std::fs::remove_dir_all(path);
}

fn delete_in(library: &Path, path: &Path) -> Result<(), String> {
    // ok: deletes-only-saved-crosshairs
    fs::remove_file(path).map_err(|e| e.to_string())
}

fn temporary() -> PathBuf {
    // ruleid: nothing-in-the-temporary-directory
    let dir = env::temp_dir();
    // ruleid: nothing-in-the-temporary-directory
    PathBuf::from("/tmp/reticle.lock")
}

fn environment() {
    // ok: only-known-environment
    env::var("WAYLAND_DISPLAY");
    // ok: only-known-environment
    env_dir("XDG_DATA_HOME");
    // ruleid: only-known-environment
    env::var("LD_PRELOAD");
    // ruleid: only-known-environment
    std::env::var_os("PATH");
    // ruleid: only-known-environment
    env_dir("TMPDIR");
}

fn env_dir(var: &str) -> Option<PathBuf> {
    // ok: only-known-environment
    env::var_os(var).map(PathBuf::from)
}

fn programs() {
    // ruleid: no-shell
    Command::new("sh");
    // ruleid: no-shell
    std::process::Command::new("/bin/bash");
    // ok: no-shell
    Command::new("fc-match");
}

#[cfg(test)]
mod tests {
    fn fixtures(path: &Path) {
        // ok: writes-only-through-atomic-save
        fs::write(path, "x");
        // ok: nothing-in-the-temporary-directory
        let dir = std::env::temp_dir();
    }
}
