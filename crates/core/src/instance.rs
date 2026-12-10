/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

//! Finding and signalling the overlay running on this Wayland display.
//!
//! The overlay holds an exclusive lock on its lock file for as long as it runs and writes its
//! PID there. A held lock is the only proof of life: a stale PID in an unlocked file is ignored.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process};

use crate::paths;

/// Hides or shows the crosshair.
pub const TOGGLE: Signal = Signal::USR1;

pub struct Instance {
    _file: File,
}

/// Opens the lock file without following a symlink in its place.
fn open(path: &Path, write: bool) -> io::Result<File> {
    if write && let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    OpenOptions::new()
        .read(true)
        .write(write)
        .create(write)
        .truncate(false)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)
}

impl Instance {
    /// Claims the display for this process, or returns `None` if an overlay already runs there.
    pub fn claim() -> io::Result<Option<Instance>> {
        Instance::claim_at(&paths::instance_lock()?)
    }

    fn claim_at(path: &Path) -> io::Result<Option<Instance>> {
        let mut file = open(path, true)?;
        let mut attempts = 0;
        loop {
            match file.try_lock() {
                Ok(()) => break,
                // `Running::find` holds a shared lock for an instant; only a lock that stays
                // held belongs to another overlay.
                Err(TryLockError::WouldBlock) if attempts < 5 => {
                    attempts += 1;
                    thread::sleep(Duration::from_millis(10));
                }
                Err(TryLockError::WouldBlock) => return Ok(None),
                Err(TryLockError::Error(e)) => return Err(e),
            }
        }
        file.set_len(0)?;
        file.rewind()?;
        writeln!(file, "{}", std::process::id())?;
        file.flush()?;
        Ok(Some(Instance { _file: file }))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    pub pid: Option<i32>,
    lock: PathBuf,
}

impl Running {
    /// The overlay running on this display, if there is one.
    pub fn find() -> io::Result<Option<Running>> {
        Running::find_at(&paths::instance_lock()?)
    }

    fn find_at(path: &Path) -> io::Result<Option<Running>> {
        let mut file = match open(path, false) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        match file.try_lock_shared() {
            Ok(()) => return Ok(None),
            Err(TryLockError::WouldBlock) => {}
            Err(TryLockError::Error(e)) => return Err(e),
        }
        let mut text = String::new();
        file.read_to_string(&mut text)?;
        Ok(Some(Running {
            pid: text.trim().parse().ok().filter(|&pid: &i32| pid > 0),
            lock: path.to_owned(),
        }))
    }

    pub fn signal(&self, signal: Signal) -> io::Result<()> {
        let pid = self
            .pid
            .and_then(Pid::from_raw)
            .ok_or_else(|| io::Error::other("the running overlay has not written its PID yet"))?;
        kill_process(pid, signal).map_err(io::Error::from)
    }

    /// Asks the overlay to quit and waits until it has.
    pub fn stop(&self, timeout: Duration) -> io::Result<()> {
        self.signal(Signal::TERM)?;
        let deadline = Instant::now() + timeout;
        while Running::find_at(&self.lock)?.is_some() {
            if Instant::now() > deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the overlay did not quit in time",
                ));
            }
            thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claim_find_release() {
        let dir = std::env::temp_dir().join(format!("reticle-instance-{}", std::process::id()));
        let lock = dir.join("test.lock");
        assert_eq!(Running::find_at(&lock).unwrap(), None);

        let claimed = Instance::claim_at(&lock)
            .unwrap()
            .expect("first claim wins");
        assert!(Instance::claim_at(&lock).unwrap().is_none());
        let running = Running::find_at(&lock)
            .unwrap()
            .expect("held lock is found");
        assert_eq!(running.pid, Some(std::process::id() as i32));

        drop(claimed);
        assert_eq!(Running::find_at(&lock).unwrap(), None);
        assert!(Instance::claim_at(&lock).unwrap().is_some());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ignores_pids_that_would_signal_a_group() {
        let dir = std::env::temp_dir().join(format!("reticle-pid-{}", std::process::id()));
        let lock = dir.join("test.lock");
        let _claimed = Instance::claim_at(&lock).unwrap().unwrap();
        for text in ["-1", "0", "-42", "nonsense"] {
            fs::write(&lock, text).unwrap();
            let running = Running::find_at(&lock).unwrap().unwrap();
            assert_eq!(running.pid, None, "{text}");
            assert!(running.signal(TOGGLE).is_err());
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn never_follows_a_symlink() {
        let dir = std::env::temp_dir().join(format!("reticle-link-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("precious");
        fs::write(&target, "keep me").unwrap();
        let lock = dir.join("test.lock");
        std::os::unix::fs::symlink(&target, &lock).unwrap();
        assert!(Instance::claim_at(&lock).is_err());
        assert!(Running::find_at(&lock).is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "keep me");
        fs::remove_dir_all(dir).unwrap();
    }
}
