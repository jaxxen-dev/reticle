/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

//! Crosshairs that ship with reticle, embedded from `presets/`.

use crate::crosshair::Crosshair;

pub struct Preset {
    pub id: &'static str,
    source: &'static str,
}

macro_rules! presets {
    ($($id:literal),* $(,)?) => {
        &[$(Preset { id: $id, source: include_str!(concat!("../presets/", $id, ".kdl")) }),*]
    };
}

pub const PRESETS: &[Preset] = presets![
    "cross-2px",
    "cross-outlined",
    "cross",
    "cross-dot",
    "compact-2px",
    "compact",
    "dot",
    "pinpoint",
    "t",
    "plus",
    "circle",
    "x",
    "corners",
    "chevron",
    "pincer",
    "scope",
];

pub const DEFAULT: &str = "cross-2px";

impl Preset {
    pub fn crosshair(&self) -> Crosshair {
        Crosshair::parse(self.source).expect("built-in presets are valid")
    }
}

pub fn get(id: &str) -> Option<Crosshair> {
    PRESETS.iter().find(|p| p.id == id).map(Preset::crosshair)
}

pub fn default() -> Crosshair {
    get(DEFAULT).expect("the default preset exists")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_is_valid_and_mirrored() {
        assert!(PRESETS.iter().any(|p| p.id == DEFAULT));
        for preset in PRESETS {
            let c = preset.crosshair();
            assert!(!c.name.is_empty(), "{} has a name", preset.id);
            assert!(!c.is_blank(), "{} is not blank", preset.id);
            for y in 0..c.height() {
                for x in 0..c.width() {
                    assert_eq!(
                        c.get(x, y),
                        c.get(c.width() - 1 - x, y),
                        "{} is mirrored",
                        preset.id
                    );
                }
            }
            assert_eq!(
                Crosshair::parse(&c.to_kdl()).unwrap(),
                c,
                "{} round-trips",
                preset.id
            );
        }
    }

    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<_> = PRESETS.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), PRESETS.len());
    }
}
