/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

use iced::mouse::Cursor;
use iced::widget::canvas::{self, Cache, Geometry};
use iced::{Point, Rectangle, Renderer, Size, Theme};
use reticle_core::Crosshair;

use crate::style;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Backdrop {
    #[default]
    Split,
    Dark,
    Light,
}

impl Backdrop {
    pub const ALL: [Backdrop; 3] = [Backdrop::Split, Backdrop::Dark, Backdrop::Light];

    pub fn label(self) -> &'static str {
        match self {
            Backdrop::Split => "Split",
            Backdrop::Dark => "Dark",
            Backdrop::Light => "Light",
        }
    }
}

/// The crosshair at its real size: one crosshair pixel is `scale` physical pixels.
pub struct Preview<'a> {
    pub crosshair: &'a Crosshair,
    pub cache: &'a Cache,
    pub backdrop: Backdrop,
    pub scale_factor: f32,
}

impl canvas::Program<crate::app::Message> for Preview<'_> {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _: Cursor,
    ) -> Vec<Geometry> {
        let geometry = self.cache.draw(renderer, bounds.size(), |frame| {
            let size = bounds.size();
            match self.backdrop {
                Backdrop::Dark => frame.fill_rectangle(Point::ORIGIN, size, style::BACKDROP_DARK),
                Backdrop::Light => frame.fill_rectangle(Point::ORIGIN, size, style::BACKDROP_LIGHT),
                Backdrop::Split => {
                    let half = Size::new(size.width / 2.0, size.height);
                    frame.fill_rectangle(Point::ORIGIN, half, style::BACKDROP_DARK);
                    frame.fill_rectangle(Point::new(half.width, 0.0), half, style::BACKDROP_LIGHT);
                }
            }

            // Work in physical pixels, so every crosshair pixel covers whole screen pixels.
            let sf = self.scale_factor.max(0.25);
            let local = |physical: i64, origin: f32| physical as f32 / sf - origin;
            let left = (bounds.x * sf).ceil() as i64;
            let right = ((bounds.x + bounds.width) * sf).floor() as i64;
            let top = (bounds.y * sf).ceil() as i64;
            let bottom = ((bounds.y + bounds.height) * sf).floor() as i64;

            let scale = i64::from(self.crosshair.scale());
            let (w, h) = (
                i64::from(self.crosshair.width()),
                i64::from(self.crosshair.height()),
            );
            let x0 = left + (right - left) / 2 - (w * scale) / 2;
            let y0 = top + (bottom - top) / 2 - (h * scale) / 2;

            for y in 0..h {
                for x in 0..w {
                    let p = self.crosshair.get(x as u32, y as u32);
                    if p.is_transparent() {
                        continue;
                    }
                    let (px, py) = (x0 + x * scale, y0 + y * scale);
                    let at = Point::new(local(px, bounds.x), local(py, bounds.y));
                    let end = Point::new(local(px + scale, bounds.x), local(py + scale, bounds.y));
                    frame.fill_rectangle(
                        at,
                        Size::new(end.x - at.x, end.y - at.y),
                        style::color(p),
                    );
                }
            }
        });
        vec![geometry]
    }
}
