/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

use iced::mouse::{self, Button, Cursor};
use iced::widget::canvas::{self, Cache, Event, Fill, Frame, Geometry, Path, Stroke, fill};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};
use reticle_core::Crosshair;

use crate::app::Message;
use crate::edit::{self, Mirror};
use crate::style;

pub struct Grid<'a> {
    pub crosshair: &'a Crosshair,
    pub cache: &'a Cache,
    pub mirror: Mirror,
    pub scale_factor: f32,
}

#[derive(Default)]
pub struct State {
    hover: Option<(u32, u32)>,
    dragging: bool,
}

struct Layout {
    origin: Point,
    cell: f32,
}

impl Grid<'_> {
    fn layout(&self, size: Size) -> Layout {
        let (w, h) = (
            self.crosshair.width() as f32,
            self.crosshair.height() as f32,
        );
        let cell = ((size.width - 24.0) / w)
            .min((size.height - 24.0) / h)
            .floor()
            .clamp(2.0, 56.0);
        Layout {
            origin: Point::new(
                ((size.width - cell * w) / 2.0).floor(),
                ((size.height - cell * h) / 2.0).floor(),
            ),
            cell,
        }
    }

    fn cell_at(&self, bounds: Rectangle, cursor: Cursor) -> Option<(u32, u32)> {
        let p = cursor.position_in(bounds)?;
        let layout = self.layout(bounds.size());
        let x = ((p.x - layout.origin.x) / layout.cell).floor();
        let y = ((p.y - layout.origin.y) / layout.cell).floor();
        let inside = x >= 0.0
            && y >= 0.0
            && x < self.crosshair.width() as f32
            && y < self.crosshair.height() as f32;
        inside.then_some((x as u32, y as u32))
    }
}

impl canvas::Program<Message> for Grid<'_> {
    type State = State;

    fn update(
        &self,
        state: &mut State,
        event: &Event,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Option<canvas::Action<Message>> {
        let cell = self.cell_at(bounds, cursor);
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if cell == state.hover {
                    return None;
                }
                state.hover = cell;
                let message = match (state.dragging, cell) {
                    (true, Some((x, y))) => Message::StrokeTo { x, y },
                    _ => Message::Hover(cell),
                };
                Some(canvas::Action::publish(message).and_capture())
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                state.hover = None;
                Some(canvas::Action::publish(Message::Hover(None)))
            }
            Event::Mouse(mouse::Event::ButtonPressed(Button::Left | Button::Right))
                if state.dragging =>
            {
                Some(canvas::Action::capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(button @ (Button::Left | Button::Right))) => {
                let (x, y) = cell?;
                state.dragging = true;
                let erase = *button == Button::Right;
                Some(canvas::Action::publish(Message::StrokeStart { x, y, erase }).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(Button::Left | Button::Right))
                if state.dragging =>
            {
                state.dragging = false;
                Some(canvas::Action::publish(Message::StrokeEnd).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: Cursor,
    ) -> Vec<Geometry> {
        let layout = self.layout(bounds.size());
        let (w, h) = (self.crosshair.width(), self.crosshair.height());
        let cell = layout.cell;
        let o = layout.origin;
        let full = Size::new(cell * w as f32, cell * h as f32);

        let pixels = self.cache.draw(renderer, bounds.size(), |frame| {
            for y in 0..h {
                for x in 0..w {
                    let at = Point::new(o.x + x as f32 * cell, o.y + y as f32 * cell);
                    let checker = if (x + y) % 2 == 0 {
                        style::CHECKER_LIGHT
                    } else {
                        style::CHECKER_DARK
                    };
                    frame.fill_rectangle(at, Size::new(cell, cell), checker);
                    let p = self.crosshair.get(x, y);
                    if !p.is_transparent() {
                        frame.fill_rectangle(at, Size::new(cell, cell), style::color(p));
                    }
                }
            }

            if cell >= 6.0 {
                let line = Color {
                    a: 0.07,
                    ..Color::WHITE
                };
                for x in 1..w {
                    frame.fill_rectangle(
                        Point::new(o.x + x as f32 * cell, o.y),
                        Size::new(1.0, full.height),
                        line,
                    );
                }
                for y in 1..h {
                    frame.fill_rectangle(
                        Point::new(o.x, o.y + y as f32 * cell),
                        Size::new(full.width, 1.0),
                        line,
                    );
                }
            }

            let guide = Color {
                a: 0.9,
                ..theme.palette().primary
            };
            for gx in center_lines(w) {
                frame.fill_rectangle(
                    Point::new(o.x + gx as f32 * cell, o.y - 8.0),
                    Size::new(1.0, full.height + 16.0),
                    guide,
                );
            }
            for gy in center_lines(h) {
                frame.fill_rectangle(
                    Point::new(o.x - 8.0, o.y + gy as f32 * cell),
                    Size::new(full.width + 16.0, 1.0),
                    guide,
                );
            }
            frame.stroke_rectangle(
                o,
                full,
                Stroke::default().with_width(1.0).with_color(Color {
                    a: 0.25,
                    ..Color::WHITE
                }),
            );
        });

        // The renderer repaints only what changed, by each primitive's bounds, and skips areas
        // thinner than a logical pixel, so each outline is one ring snapped to screen pixels.
        let mut hover = Frame::new(renderer, bounds.size());
        if let Some((hx, hy)) = state.hover {
            let sf = self.scale_factor.max(0.25);
            let snap_x = |x: f32| ((bounds.x + x) * sf).round() / sf - bounds.x;
            let snap_y = |y: f32| ((bounds.y + y) * sf).round() / sf - bounds.y;
            let line = sf.round().max(1.0) / sf;
            let ring = Fill {
                style: canvas::Style::Solid(Color {
                    a: 0.9,
                    ..Color::WHITE
                }),
                rule: fill::Rule::EvenOdd,
            };
            for (x, y) in edit::mirrored(self.crosshair, hx, hy, self.mirror) {
                let left = snap_x(o.x + x as f32 * cell);
                let top = snap_y(o.y + y as f32 * cell);
                let width = snap_x(o.x + (x + 1) as f32 * cell) - left;
                let height = snap_y(o.y + (y + 1) as f32 * cell) - top;
                let outline = Path::new(|path| {
                    path.rectangle(Point::new(left, top), Size::new(width, height));
                    path.rectangle(
                        Point::new(left + line, top + line),
                        Size::new(width - 2.0 * line, height - 2.0 * line),
                    );
                });
                hover.fill(&outline, ring);
            }
        }

        vec![pixels, hover.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _state: &State,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> mouse::Interaction {
        if self.cell_at(bounds, cursor).is_some() {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::default()
        }
    }
}

/// Grid lines through the aim point: either side of the middle cell, or between the two middle
/// cells when the side is even.
fn center_lines(n: u32) -> Vec<u32> {
    if n % 2 == 1 {
        vec![n / 2, n / 2 + 1]
    } else {
        vec![n / 2]
    }
}
