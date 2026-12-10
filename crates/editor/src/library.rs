/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use reticle_core::{Crosshair, paths, presets};

/// Something the editor can load: a built-in preset, a crosshair saved by name, or a saved file
/// that did not load when the menu was read.
#[derive(Clone, PartialEq, Debug)]
pub enum Entry {
    Preset { id: &'static str, name: String },
    Saved { path: PathBuf, name: String },
    Unreadable { path: PathBuf },
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Entry::Preset { name, .. } => write!(f, "{name}"),
            Entry::Saved { name, .. } => write!(f, "{name}  (saved)"),
            Entry::Unreadable { path } => {
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                write!(f, "{file}  (cannot load)")
            }
        }
    }
}

impl Entry {
    pub fn load(&self) -> Result<Crosshair, String> {
        match self {
            Entry::Preset { id, .. } => {
                presets::get(id).ok_or_else(|| format!("there is no preset {id}"))
            }
            Entry::Saved { path, .. } | Entry::Unreadable { path } => {
                Crosshair::load(path).map_err(|e| format!("{}: {e}", path.display()))
            }
        }
    }

    /// The file of a crosshair the user saved.
    pub fn saved_path(&self) -> Option<&Path> {
        match self {
            Entry::Preset { .. } => None,
            Entry::Saved { path, .. } | Entry::Unreadable { path } => Some(path),
        }
    }
}

pub fn entries() -> Vec<Entry> {
    let mut entries: Vec<Entry> = presets::PRESETS
        .iter()
        .map(|p| Entry::Preset {
            id: p.id,
            name: p.crosshair().name,
        })
        .collect();
    if let Ok(dir) = paths::library_dir() {
        entries.extend(saved(&dir));
    }
    entries
}

fn saved(dir: &Path) -> Vec<Entry> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut saved: Vec<Entry> = read
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "kdl"))
        .map(|path| match Crosshair::load(&path) {
            Ok(c) if c.name.is_empty() => Entry::Saved {
                name: path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                path,
            },
            Ok(c) => Entry::Saved { path, name: c.name },
            Err(_) => Entry::Unreadable { path },
        })
        .collect();
    saved.sort_by_key(|e| e.to_string().to_lowercase());
    saved
}

/// A file name for a crosshair name: lowercase letters, digits and dashes.
pub fn file_name(name: &str) -> String {
    let mut slug = String::new();
    for c in name.trim().chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "crosshair.kdl".to_owned()
    } else {
        format!("{slug}.kdl")
    }
}

/// Deletes a crosshair the user saved. Anything else, the presets included, is refused.
pub fn delete(path: &Path) -> Result<(), String> {
    let library = paths::library_dir().map_err(|e| e.to_string())?;
    delete_in(&library, path)
}

fn delete_in(library: &Path, path: &Path) -> Result<(), String> {
    let saved = path.parent() == Some(library) && path.extension().is_some_and(|e| e == "kdl");
    if !saved {
        return Err(format!(
            "{} is not one of your saved crosshairs",
            path.display()
        ));
    }
    fs::remove_file(path).map_err(|e| format!("Could not delete {}: {e}", path.display()))
}

/// Where a crosshair with this name is saved.
pub fn path_for(name: &str) -> Result<PathBuf, String> {
    let library =
        paths::library_dir().map_err(|e| format!("Could not find your crosshairs: {e}"))?;
    Ok(library.join(file_name(name)))
}

/// Whether saving `crosshair` to `path` would replace a different crosshair.
pub fn replaces_another(crosshair: &Crosshair, path: &Path) -> bool {
    path.exists() && Crosshair::load(path).ok().as_ref() != Some(crosshair)
}

pub fn save(crosshair: &Crosshair, path: &Path) -> Result<(), String> {
    crosshair
        .save(path)
        .map_err(|e| format!("Could not save {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletes_only_saved_crosshairs() {
        let library = std::env::temp_dir().join(format!("reticle-library-{}", std::process::id()));
        let elsewhere = library.join("nested");
        fs::create_dir_all(&elsewhere).unwrap();
        let saved = library.join("mine.kdl");
        let note = library.join("notes.txt");
        let outside = elsewhere.join("other.kdl");
        for file in [&saved, &note, &outside] {
            fs::write(file, "pixels \".\"").unwrap();
        }
        assert!(delete_in(&library, &note).is_err());
        assert!(delete_in(&library, &outside).is_err());
        assert!(note.exists() && outside.exists());
        delete_in(&library, &saved).unwrap();
        assert!(!saved.exists());
        assert!(delete_in(&library, &saved).is_err());
        fs::remove_dir_all(library).unwrap();
    }

    #[test]
    fn lists_unreadable_files() {
        let library =
            std::env::temp_dir().join(format!("reticle-unreadable-{}", std::process::id()));
        fs::create_dir_all(&library).unwrap();
        let good = library.join("good.kdl");
        let bad = library.join("bad.kdl");
        fs::write(&good, "name \"Good\"\npixels \".\"").unwrap();
        fs::write(&bad, "pixels \"?\"").unwrap();
        fs::write(library.join("notes.txt"), "").unwrap();
        let entries = saved(&library);
        assert_eq!(
            entries,
            [
                Entry::Unreadable { path: bad.clone() },
                Entry::Saved {
                    path: good,
                    name: "Good".into()
                },
            ]
        );
        assert!(entries[0].load().unwrap_err().contains("bad.kdl"));
        fs::write(&bad, "pixels \".\"").unwrap();
        assert!(entries[0].load().is_ok());
        fs::remove_dir_all(library).unwrap();
    }

    #[test]
    fn asks_before_replacing_another_crosshair() {
        let dir = std::env::temp_dir().join(format!("reticle-replace-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("mine.kdl");
        let mut mine = presets::default();
        mine.name = "Mine".into();
        assert!(!replaces_another(&mine, &path));
        save(&mine, &path).unwrap();
        assert!(!replaces_another(&mine, &path));
        let mut other = presets::get("dot").unwrap();
        other.name = "Mine".into();
        assert!(replaces_another(&other, &path));
        fs::write(&path, "not kdl {").unwrap();
        assert!(replaces_another(&mine, &path));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn file_names() {
        assert_eq!(file_name("My Cross #2"), "my-cross-2.kdl");
        assert_eq!(file_name("  ../../etc  "), "etc.kdl");
        assert_eq!(file_name("Ünïcode ok"), "ünïcode-ok.kdl");
        assert_eq!(file_name("***"), "crosshair.kdl");
    }
}
