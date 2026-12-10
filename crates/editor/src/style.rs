/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

use iced::theme::Palette;
use iced::widget::{button, container};
use iced::{Background, Border, Color, Theme, color};
use reticle_core::Rgba;

pub const CHECKER_LIGHT: Color = color!(0x34373e);
pub const CHECKER_DARK: Color = color!(0x2a2d33);
pub const BACKDROP_DARK: Color = color!(0x1b1d22);
pub const BACKDROP_LIGHT: Color = color!(0xd9dce1);

pub fn theme() -> Theme {
    Theme::custom(
        "Reticle",
        Palette {
            background: color!(0x15171b),
            text: color!(0xe4e6eb),
            primary: color!(0x3ddc84),
            success: color!(0x3ddc84),
            warning: color!(0xf2c14e),
            danger: color!(0xf25f5c),
        },
    )
}

pub fn color(p: Rgba) -> Color {
    Color::from_rgba8(p.r, p.g, p.b, f32::from(p.a) / 255.0)
}

pub fn panel(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(Background::Color(palette.background.weak.color)),
        border: Border {
            radius: 8.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

pub fn canvas_panel(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(Background::Color(palette.background.base.color)),
        border: Border {
            radius: 8.0.into(),
            width: 1.0,
            color: palette.background.strong.color,
        },
        ..container::Style::default()
    }
}

pub fn swatch(fill: Rgba, selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let palette = theme.extended_palette();
        let border_color = match (selected, status) {
            (true, _) => palette.primary.strong.color,
            (false, button::Status::Hovered) => palette.background.strongest.color,
            _ => palette.background.strong.color,
        };
        button::Style {
            background: Some(Background::Color(if fill.is_transparent() {
                CHECKER_LIGHT
            } else {
                color(fill)
            })),
            border: Border {
                radius: 4.0.into(),
                width: if selected { 2.0 } else { 1.0 },
                color: border_color,
            },
            ..button::Style::default()
        }
    }
}

pub fn toggle(active: bool) -> fn(&Theme, button::Status) -> button::Style {
    if active {
        button::primary
    } else {
        button::secondary
    }
}
