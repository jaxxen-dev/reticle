/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

use reticle_core::{Crosshair, Rgba};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Pencil,
    Eraser,
    Fill,
    Picker,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Mirror {
    pub horizontal: bool,
    pub vertical: bool,
}

/// The cell and its mirror images, without duplicates.
pub fn mirrored(c: &Crosshair, x: u32, y: u32, mirror: Mirror) -> Vec<(u32, u32)> {
    let mx = c.width() - 1 - x;
    let my = c.height() - 1 - y;
    let mut cells = vec![(x, y)];
    if mirror.horizontal {
        cells.push((mx, y));
    }
    if mirror.vertical {
        cells.push((x, my));
    }
    if mirror.horizontal && mirror.vertical {
        cells.push((mx, my));
    }
    cells.sort_unstable();
    cells.dedup();
    cells
}

pub fn paint(c: &mut Crosshair, x: u32, y: u32, color: Rgba, mirror: Mirror) {
    for (x, y) in mirrored(c, x, y, mirror) {
        c.set(x, y, color);
    }
}

/// Paints every cell on the line between two cells, so fast drags leave no gaps.
pub fn line(c: &mut Crosshair, from: (u32, u32), to: (u32, u32), color: Rgba, mirror: Mirror) {
    let (mut x, mut y) = (i64::from(from.0), i64::from(from.1));
    let (x1, y1) = (i64::from(to.0), i64::from(to.1));
    let dx = (x1 - x).abs();
    let dy = -(y1 - y).abs();
    let sx = if x < x1 { 1 } else { -1 };
    let sy = if y < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        paint(c, x as u32, y as u32, color, mirror);
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// Flood-fills the 4-connected area of one color around each mirrored cell.
pub fn fill(c: &mut Crosshair, x: u32, y: u32, color: Rgba, mirror: Mirror) {
    for (x, y) in mirrored(c, x, y, mirror) {
        let target = c.get(x, y);
        if target == color {
            continue;
        }
        let mut stack = vec![(x, y)];
        while let Some((x, y)) = stack.pop() {
            if c.get(x, y) != target {
                continue;
            }
            c.set(x, y, color);
            if x > 0 {
                stack.push((x - 1, y));
            }
            if y > 0 {
                stack.push((x, y - 1));
            }
            if x + 1 < c.width() {
                stack.push((x + 1, y));
            }
            if y + 1 < c.height() {
                stack.push((x, y + 1));
            }
        }
    }
}

/// The distinct colors in the crosshair, in reading order.
pub fn colors(c: &Crosshair) -> Vec<Rgba> {
    let mut seen = Vec::new();
    for &p in c.pixels() {
        if !p.is_transparent() && !seen.contains(&p) {
            seen.push(p);
        }
    }
    seen
}

/// The color the crosshair is mostly drawn in: its most common bright color, or else its most
/// common color.
pub fn main_color(c: &Crosshair) -> Option<Rgba> {
    let mut counts: Vec<(Rgba, usize)> = Vec::new();
    for &p in c.pixels().iter().filter(|p| !p.is_transparent()) {
        match counts.iter_mut().find(|(known, _)| *known == p) {
            Some((_, n)) => *n += 1,
            None => counts.push((p, 1)),
        }
    }
    let bright = |p: &Rgba| p.r.max(p.g).max(p.b) >= 128;
    counts
        .iter()
        .filter(|(p, _)| bright(p))
        .max_by_key(|(_, n)| *n)
        .or_else(|| counts.iter().max_by_key(|(_, n)| *n))
        .map(|(p, _)| *p)
}

/// A run of moves and resizes, each worked out from the drawing as it was before the first of
/// them, so pixels pushed past an edge come back when moved or grown back.
pub struct Reframe {
    base: Crosshair,
    dx: i64,
    dy: i64,
}

impl Reframe {
    pub fn new(base: Crosshair) -> Self {
        Reframe { base, dx: 0, dy: 0 }
    }

    /// Moves by `(dx, dy)` more and frames the drawing `width` × `height`, keeping the name and
    /// pixel size of `current`.
    pub fn apply(
        &mut self,
        current: &Crosshair,
        width: u32,
        height: u32,
        dx: i64,
        dy: i64,
    ) -> Crosshair {
        self.dx += dx;
        self.dy += dy;
        let mut next = self.base.reframed(width, height, self.dx, self.dy);
        next.name.clone_from(&current.name);
        next.set_scale(current.scale());
        next
    }
}

const HISTORY_LIMIT: usize = 200;

#[derive(Default)]
pub struct History {
    undo: Vec<Crosshair>,
    redo: Vec<Crosshair>,
}

impl History {
    /// Records the state before a change.
    pub fn record(&mut self, before: Crosshair) {
        if self.undo.last() == Some(&before) {
            return;
        }
        self.undo.push(before);
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self, current: &mut Crosshair) -> bool {
        match self.undo.pop() {
            Some(previous) => {
                self.redo.push(std::mem::replace(current, previous));
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self, current: &mut Crosshair) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(current, next));
                true
            }
            None => false,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgba = Rgba::opaque(255, 0, 0);

    fn lit(c: &Crosshair) -> Vec<(u32, u32)> {
        (0..c.height())
            .flat_map(|y| (0..c.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| !c.get(x, y).is_transparent())
            .collect()
    }

    #[test]
    fn mirrors_into_every_quadrant() {
        let mut c = Crosshair::new("", 5, 4);
        paint(
            &mut c,
            0,
            0,
            RED,
            Mirror {
                horizontal: true,
                vertical: true,
            },
        );
        assert_eq!(lit(&c), vec![(0, 0), (4, 0), (0, 3), (4, 3)]);
        let cells = mirrored(
            &c,
            2,
            1,
            Mirror {
                horizontal: true,
                vertical: false,
            },
        );
        assert_eq!(cells, vec![(2, 1)]);
    }

    #[test]
    fn lines_have_no_gaps() {
        let mut c = Crosshair::new("", 9, 9);
        line(&mut c, (0, 0), (8, 4), RED, Mirror::default());
        assert_eq!(lit(&c).len(), 9);
        assert!(lit(&c).contains(&(8, 4)));
        let mut c = Crosshair::new("", 9, 9);
        line(&mut c, (4, 8), (4, 0), RED, Mirror::default());
        assert_eq!(lit(&c).len(), 9);
    }

    #[test]
    fn fill_stays_inside_borders() {
        let mut c = Crosshair::new("", 5, 5);
        for i in 0..5 {
            c.set(2, i, RED);
        }
        fill(&mut c, 0, 0, Rgba::opaque(0, 0, 255), Mirror::default());
        assert_eq!(c.get(1, 4), Rgba::opaque(0, 0, 255));
        assert_eq!(c.get(3, 0), Rgba::TRANSPARENT);
        fill(
            &mut c,
            4,
            4,
            Rgba::opaque(0, 0, 255),
            Mirror {
                horizontal: true,
                vertical: false,
            },
        );
        assert_eq!(c.get(3, 0), Rgba::opaque(0, 0, 255));
    }

    #[test]
    fn moving_past_an_edge_and_back_keeps_every_pixel() {
        let original = reticle_core::presets::default();
        let (w, h) = (original.width(), original.height());
        let mut frame = Reframe::new(original.clone());
        let mut c = original.clone();
        for _ in 0..4 {
            c = frame.apply(&c, w, h, 1, 0);
        }
        assert_ne!(c, original);
        for _ in 0..4 {
            c = frame.apply(&c, w, h, -1, 0);
        }
        assert_eq!(c, original);
    }

    #[test]
    fn shrinking_and_growing_back_keeps_every_pixel() {
        let original = reticle_core::presets::default();
        let (w, h) = (original.width(), original.height());
        let mut frame = Reframe::new(original.clone());
        let mut c = frame.apply(&original, 5, 5, 0, 0);
        c = frame.apply(&c, 5, 5, 0, 2);
        c = frame.apply(&c, w, 9, 0, 0);
        c = frame.apply(&c, w, h, 0, -2);
        assert_eq!(c, original);
    }

    #[test]
    fn history_undoes_and_redoes() {
        let mut history = History::default();
        let mut c = Crosshair::new("", 2, 2);
        history.record(c.clone());
        c.set(0, 0, RED);
        history.record(c.clone());
        c.set(1, 1, RED);
        assert!(history.undo(&mut c));
        assert_eq!(lit(&c), vec![(0, 0)]);
        assert!(history.undo(&mut c));
        assert!(lit(&c).is_empty());
        assert!(!history.undo(&mut c));
        assert!(history.redo(&mut c));
        assert!(history.redo(&mut c));
        assert_eq!(lit(&c), vec![(0, 0), (1, 1)]);
        assert!(!history.can_redo());
    }

    #[test]
    fn main_color_prefers_bright_strokes_over_outlines() {
        let outlined = reticle_core::presets::get("cross-outlined").unwrap();
        assert_eq!(main_color(&outlined), Some(Rgba::opaque(0, 255, 0)));
        let mut dark = Crosshair::new("", 2, 1);
        dark.set(0, 0, Rgba::opaque(10, 10, 10));
        assert_eq!(main_color(&dark), Some(Rgba::opaque(10, 10, 10)));
        assert_eq!(main_color(&Crosshair::new("", 1, 1)), None);
    }

    #[test]
    fn colors_in_reading_order() {
        let mut c = Crosshair::new("", 3, 1);
        c.set(2, 0, RED);
        c.set(0, 0, Rgba::opaque(0, 255, 0));
        c.set(1, 0, RED);
        assert_eq!(colors(&c), vec![Rgba::opaque(0, 255, 0), RED]);
    }
}
