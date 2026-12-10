/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

use std::env;
use std::io;
use std::path::PathBuf;

fn env_dir(var: &str) -> Option<PathBuf> {
    env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

/// Everything reticle keeps: the files the editor and `reticle use` write.
pub fn data_dir() -> io::Result<PathBuf> {
    env_dir("XDG_DATA_HOME")
        .or_else(|| env::home_dir().map(|home| home.join(".local/share")))
        .map(|dir| dir.join("reticle"))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "there is no home directory; set HOME or XDG_DATA_HOME",
            )
        })
}

/// The crosshair the overlay shows and the editor applies to.
pub fn active_crosshair() -> io::Result<PathBuf> {
    Ok(data_dir()?.join("crosshair.kdl"))
}

/// Where the editor keeps crosshairs saved by name.
pub fn library_dir() -> io::Result<PathBuf> {
    Ok(data_dir()?.join("crosshairs"))
}

/// One lock file per Wayland display, so overlays on different sessions never meet. It lives
/// in the user's private runtime directory, which Wayland itself needs.
pub fn instance_lock() -> io::Result<PathBuf> {
    let dir = env_dir("XDG_RUNTIME_DIR").ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "XDG_RUNTIME_DIR is not set; a Wayland session sets it",
        )
    })?;
    let display = env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
    let display: String = display
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    Ok(dir.join(format!("reticle-{display}.lock")))
}
