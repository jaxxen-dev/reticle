/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

mod app;
mod edit;
mod font;
mod grid;
mod library;
mod overlay;
mod preview;
mod style;

use clap::Parser;
use iced::{Font, window};
use reticle_core::placement::Placement;

/// The pixel editor for reticle's crosshairs.
///
/// The options apply to the overlay the editor starts.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(flatten)]
    placement: Placement,
}

fn main() -> iced::Result {
    let placement = Cli::parse().placement;
    let system_font = font::monospace();
    let default_font = system_font.as_ref().map_or(Font::MONOSPACE, |f| f.font);

    let boot = move || app::Editor::new(&placement);
    let mut editor = iced::application(boot, app::Editor::update, app::Editor::view)
        .title(app::Editor::title)
        .subscription(app::Editor::subscription)
        .theme(|_: &app::Editor| style::theme())
        .settings(iced::Settings {
            default_font,
            default_text_size: 14.into(),
            ..iced::Settings::default()
        })
        .window(window::Settings {
            size: iced::Size::new(1100.0, 760.0),
            min_size: Some(iced::Size::new(860.0, 600.0)),
            platform_specific: window::settings::PlatformSpecific {
                application_id: "reticle-editor".into(),
                ..Default::default()
            },
            ..window::Settings::default()
        });
    if let Some(system_font) = system_font {
        editor = editor.font(system_font.data);
    }
    editor.run()
}
