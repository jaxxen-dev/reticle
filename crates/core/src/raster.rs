/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

//! Placing a crosshair on a screen and drawing it into a `wl_shm` `ARGB8888` buffer.

use crate::crosshair::Crosshair;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

impl Rect {
    pub fn is_empty(self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    pub fn intersect(self, other: Rect) -> Rect {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        Rect {
            x,
            y,
            width: (right - x).max(0),
            height: (bottom - y).max(0),
        }
    }

    pub fn union(self, other: Rect) -> Rect {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Rect {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }
}

/// Which way a crosshair goes when it cannot sit exactly on the screen's center, because one of
/// its sides is odd and the screen's is even, or the other way around.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, clap::ValueEnum)]
pub enum Lean {
    #[default]
    DownRight,
    UpLeft,
}

/// How a crosshair is placed: centered, leaning one way if it must, then moved by an offset in
/// physical pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Position {
    pub lean: Lean,
    pub offset: (i32, i32),
}

/// The first pixel of a span `size` pixels long centered on a screen `screen` pixels long.
///
/// When both lengths are even or both are odd, the two centers coincide exactly. Otherwise the
/// span sits half a pixel down and right of the true center, or up and left of it.
pub fn origin(screen: u32, size: u32, lean: Lean) -> i64 {
    let slack = i64::from(screen) - i64::from(size);
    match lean {
        Lean::DownRight => (slack + 1).div_euclid(2),
        Lean::UpLeft => slack.div_euclid(2),
    }
}

/// Where the crosshair lands on a `width` × `height` screen, in physical pixels and unclipped.
pub fn placement(crosshair: &Crosshair, width: u32, height: u32, position: Position) -> Rect {
    let w = crosshair.width() * crosshair.scale();
    let h = crosshair.height() * crosshair.scale();
    Rect {
        x: origin(width, w, position.lean) + i64::from(position.offset.0),
        y: origin(height, h, position.lean) + i64::from(position.offset.1),
        width: i64::from(w),
        height: i64::from(h),
    }
}

/// Whether a crosshair's sides, as drawn on screen, are even or odd. Modern games aim between
/// the two middle pixels of an even-sized screen, so only even sides can center there exactly;
/// Direct3D 9 games aim at a pixel, which only odd sides can.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Parity {
    Even,
    Odd,
    Mixed,
}

impl Parity {
    pub fn of(crosshair: &Crosshair) -> Parity {
        let even = |side: u32| (side * crosshair.scale()).is_multiple_of(2);
        match (even(crosshair.width()), even(crosshair.height())) {
            (true, true) => Parity::Even,
            (false, false) => Parity::Odd,
            _ => Parity::Mixed,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Parity::Even => "even",
            Parity::Odd => "odd",
            Parity::Mixed => "mixed",
        }
    }

    pub fn advice(self) -> &'static str {
        match self {
            Parity::Even => "not recommended for Direct3D 9 games",
            Parity::Odd => "not recommended for modern games (Direct3D 10+, Vulkan, OpenGL)",
            Parity::Mixed => "not recommended for any game",
        }
    }
}

/// A tightly packed `ARGB8888` buffer.
pub struct Canvas<'a> {
    pub data: &'a mut [u8],
    pub width: u32,
    pub height: u32,
}

impl Canvas<'_> {
    fn bounds(&self) -> Rect {
        Rect {
            x: 0,
            y: 0,
            width: i64::from(self.width),
            height: i64::from(self.height),
        }
    }

    pub fn clear(&mut self, rect: Rect) {
        let rect = rect.intersect(self.bounds());
        for y in rect.y..rect.y + rect.height {
            let start = ((y * i64::from(self.width) + rect.x) * 4) as usize;
            self.data[start..start + rect.width as usize * 4].fill(0);
        }
    }

    /// Draws the crosshair over the canvas and returns the part of the canvas it covers.
    pub fn draw(&mut self, crosshair: &Crosshair, position: Position) -> Rect {
        let place = placement(crosshair, self.width, self.height, position);
        let visible = place.intersect(self.bounds());
        let scale = i64::from(crosshair.scale());
        for y in visible.y..visible.y + visible.height {
            let cy = ((y - place.y) / scale) as u32;
            let row = (y * i64::from(self.width)) as usize;
            for x in visible.x..visible.x + visible.width {
                let cx = ((x - place.x) / scale) as u32;
                let i = (row + x as usize) * 4;
                self.data[i..i + 4].copy_from_slice(&crosshair.get(cx, cy).to_argb8888());
            }
        }
        visible
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crosshair::Rgba;

    const RED: Rgba = Rgba::opaque(255, 0, 0);

    #[test]
    fn origin_centers_or_leans() {
        for lean in [Lean::DownRight, Lean::UpLeft] {
            assert_eq!(origin(2560, 2, lean), 1279);
            assert_eq!(origin(1921, 15, lean) * 2 + 15, 1921);
            assert_eq!(origin(1080, 18, lean) * 2 + 18, 1080);
            assert_eq!(origin(7, 9, lean), -1);
        }
        assert_eq!(origin(2560, 15, Lean::DownRight) + 7, 1280);
        assert_eq!(origin(2560, 15, Lean::UpLeft) + 7, 1279);
        assert_eq!(origin(1921, 20, Lean::DownRight), 951);
        assert_eq!(origin(1921, 20, Lean::UpLeft), 950);
        assert_eq!(origin(8, 11, Lean::DownRight), -1);
        assert_eq!(origin(8, 11, Lean::UpLeft), -2);
    }

    fn at(lean: Lean) -> Position {
        Position {
            lean,
            offset: (0, 0),
        }
    }

    #[test]
    fn parity_counts_the_size_on_screen() {
        assert_eq!(Parity::of(&Crosshair::new("", 4, 6)), Parity::Even);
        assert_eq!(Parity::of(&Crosshair::new("", 5, 3)), Parity::Odd);
        assert_eq!(Parity::of(&Crosshair::new("", 5, 4)), Parity::Mixed);
        let mut scaled = Crosshair::new("", 5, 3);
        scaled.set_scale(2);
        assert_eq!(Parity::of(&scaled), Parity::Even);
    }

    fn dot(width: u32, height: u32) -> Crosshair {
        let mut c = Crosshair::new("dot", width, height);
        c.set(width / 2, height / 2, RED);
        c
    }

    fn pixel(canvas: &Canvas, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * canvas.width + x) * 4) as usize;
        canvas.data[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn middle_pixel_lands_on_screen_middle_or_beside_it() {
        // (screen, crosshair, where its middle pixel lands leaning down-right, then up-left)
        for (sw, sh, cw, ch, down_right, up_left) in [
            (16, 10, 5, 5, (8, 5), (7, 4)),
            (17, 11, 5, 3, (8, 5), (8, 5)),
            (16, 10, 4, 6, (8, 5), (8, 5)),
            (17, 9, 4, 2, (9, 5), (8, 4)),
        ] {
            for (lean, expected) in [(Lean::DownRight, down_right), (Lean::UpLeft, up_left)] {
                let mut data = vec![0; (sw * sh * 4) as usize];
                let mut canvas = Canvas {
                    data: &mut data,
                    width: sw,
                    height: sh,
                };
                canvas.draw(&dot(cw, ch), at(lean));
                let lit: Vec<(u32, u32)> = (0..sh)
                    .flat_map(|y| (0..sw).map(move |x| (x, y)))
                    .filter(|&(x, y)| pixel(&canvas, x, y)[3] != 0)
                    .collect();
                assert_eq!(
                    lit,
                    vec![expected],
                    "screen {sw}x{sh}, crosshair {cw}x{ch}, {lean:?}"
                );
            }
        }
    }

    #[test]
    fn scale_and_offset() {
        let mut c = Crosshair::new("", 2, 2);
        c.set(0, 0, RED);
        c.set_scale(3);
        let mut data = vec![0; 20 * 20 * 4];
        let mut canvas = Canvas {
            data: &mut data,
            width: 20,
            height: 20,
        };
        let rect = canvas.draw(
            &c,
            Position {
                lean: Lean::DownRight,
                offset: (1, -2),
            },
        );
        assert_eq!(
            rect,
            Rect {
                x: 8,
                y: 5,
                width: 6,
                height: 6
            }
        );
        assert_eq!(pixel(&canvas, 8, 5), [0, 0, 255, 255]);
        assert_eq!(pixel(&canvas, 10, 7), [0, 0, 255, 255]);
        assert_eq!(pixel(&canvas, 11, 7)[3], 0);
        canvas.clear(rect);
        assert!(canvas.data.iter().all(|&b| b == 0));
    }

    #[test]
    fn clips_at_the_edges() {
        let mut c = Crosshair::new("", 9, 9);
        for i in 0..9 {
            c.set(i, 4, RED);
        }
        let mut data = vec![0; 4 * 4 * 4];
        let mut canvas = Canvas {
            data: &mut data,
            width: 4,
            height: 4,
        };
        let rect = canvas.draw(&c, Position::default());
        assert_eq!(
            rect,
            Rect {
                x: 0,
                y: 0,
                width: 4,
                height: 4
            }
        );
        assert_eq!((0..4).filter(|&x| pixel(&canvas, x, 2)[3] != 0).count(), 4);
        let off = canvas.draw(
            &c,
            Position {
                offset: (100, 0),
                ..Position::default()
            },
        );
        assert!(off.is_empty());
    }

    #[test]
    fn rect_union() {
        let a = Rect {
            x: 0,
            y: 0,
            width: 2,
            height: 2,
        };
        let b = Rect {
            x: 5,
            y: 1,
            width: 1,
            height: 4,
        };
        assert_eq!(
            a.union(b),
            Rect {
                x: 0,
                y: 0,
                width: 6,
                height: 5
            }
        );
        let empty = Rect {
            x: 9,
            y: 9,
            width: 0,
            height: 0,
        };
        assert_eq!(a.union(empty), a);
        assert_eq!(empty.union(b), b);
    }
}
