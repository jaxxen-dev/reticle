/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

//! The user's monospace font, so the editor follows their theme.
//!
//! cosmic-text pins the generic monospace family to Noto Sans Mono, so the font is resolved
//! with fontconfig itself and loaded by file. Builds can name a fallback font for systems
//! where fontconfig resolves nothing, or only its stock default.

use std::fs;
use std::process::Command;

use iced::Font;

const FC_MATCH: &str = match option_env!("RETICLE_FC_MATCH") {
    Some(path) => path,
    None => "fc-match",
};

const FALLBACK: Option<(&str, &str)> = match (
    option_env!("RETICLE_FALLBACK_FONT"),
    option_env!("RETICLE_FALLBACK_FAMILY"),
) {
    (Some(file), Some(family)) => Some((file, family)),
    _ => None,
};

pub struct SystemFont {
    pub font: Font,
    pub data: Vec<u8>,
}

/// Fontconfig's stock default, which means nobody chose a font, so the fallback wins over it.
const STOCK_MONOSPACE: &str = "DejaVu Sans Mono";

/// What fontconfig resolves `monospace` to, unless that is its stock default and the build has
/// a fallback font.
pub fn monospace() -> Option<SystemFont> {
    let matched = fc_match();
    let chosen = matched
        .as_ref()
        .filter(|(family, _)| family != STOCK_MONOSPACE);
    chosen
        .and_then(|(family, file)| load(family, file))
        .or_else(fallback)
        .or_else(|| {
            matched
                .as_ref()
                .and_then(|(family, file)| load(family, file))
        })
}

fn fc_match() -> Option<(String, String)> {
    let output = Command::new(FC_MATCH)
        .args(["--format", "%{family[0]}\n%{file}", "monospace"])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let text = String::from_utf8(output.stdout).ok()?;
    let (family, file) = text.split_once('\n')?;
    (!family.is_empty()).then(|| (family.to_owned(), file.to_owned()))
}

fn load(family: &str, file: &str) -> Option<SystemFont> {
    let data = fs::read(file).ok()?;
    let family: &'static str = Box::leak(family.to_owned().into_boxed_str());
    Some(SystemFont {
        font: Font::with_name(family),
        data,
    })
}

fn fallback() -> Option<SystemFont> {
    let (file, family) = FALLBACK?;
    Some(SystemFont {
        font: Font::with_name(family),
        data: fs::read(file).ok()?,
    })
}
