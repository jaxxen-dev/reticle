/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::keyboard::{self, Key, key::Named};
use iced::widget::canvas::Cache;
use iced::widget::{
    Column, button, canvas, checkbox, column, container, pick_list, row, scrollable, slider, space,
    text, text_input,
};
use iced::{Center, Color, Element, Fill, Subscription, Task, Theme, event, time, window};
use reticle_core::placement::Placement;
use reticle_core::raster::{Lean, Parity};
use reticle_core::{Crosshair, LoadError, MAX_SCALE, MAX_SIZE, Rgba, paths, presets};

use crate::edit::{self, History, Mirror, Reframe, Tool};
use crate::grid::Grid;
use crate::library::{self, Entry};
use crate::overlay::Overlay;
use crate::preview::{Backdrop, Preview};
use crate::style;

const SWATCHES: [Rgba; 8] = [
    Rgba::opaque(0x00, 0xff, 0x00),
    Rgba::opaque(0x00, 0xff, 0xff),
    Rgba::opaque(0xff, 0xff, 0x00),
    Rgba::opaque(0xff, 0x30, 0x30),
    Rgba::opaque(0xff, 0x40, 0xff),
    Rgba::opaque(0xff, 0x80, 0x00),
    Rgba::opaque(0xff, 0xff, 0xff),
    Rgba::opaque(0x00, 0x00, 0x00),
];

const SHORTCUTS: &str = "B E G I tools · arrows move · Ctrl+Z undo · Ctrl+S apply";

pub struct Editor {
    crosshair: Crosshair,
    applied: Crosshair,
    color: Rgba,
    hex: String,
    tool: Tool,
    mirror: Mirror,
    history: History,
    reframe: Option<Reframe>,
    stroke: Option<Stroke>,
    hover: Option<(u32, u32)>,
    grid_cache: Cache,
    preview_cache: Cache,
    name: String,
    entries: Vec<Entry>,
    saved: Option<PathBuf>,
    confirm: Option<Confirm>,
    backdrop: Backdrop,
    live: bool,
    overlay: Overlay,
    placement: Option<String>,
    status: Status,
    scale_factor: f32,
}

struct Stroke {
    last: (u32, u32),
    color: Rgba,
    before: Crosshair,
}

enum Status {
    Info(String),
    Error(String),
}

enum Confirm {
    Delete,
    Replace(PathBuf),
}

#[derive(Debug, Clone)]
pub enum Message {
    Pick(Entry),
    Tool(Tool),
    MirrorHorizontal(bool),
    MirrorVertical(bool),
    Color(Rgba),
    Red(u8),
    Green(u8),
    Blue(u8),
    Alpha(u8),
    Hex(String),
    Width(u32),
    Height(u32),
    Scale(u32),
    Shift(i64, i64),
    Clear,
    Undo,
    Redo,
    StrokeStart { x: u32, y: u32, erase: bool },
    StrokeTo { x: u32, y: u32 },
    StrokeEnd,
    Hover(Option<(u32, u32)>),
    Name(String),
    Refresh,
    Save,
    Replace,
    Delete,
    ConfirmDelete,
    Cancel,
    Apply,
    Revert,
    Live(bool),
    Backdrop(Backdrop),
    StartOverlay,
    StopOverlay,
    Tick,
    ScaleFactor(f32),
}

fn load_active() -> (Crosshair, Status) {
    let path = match paths::active_crosshair() {
        Ok(path) => path,
        Err(e) => {
            return (
                presets::default(),
                Status::Error(format!("Could not find the active crosshair: {e}")),
            );
        }
    };
    match Crosshair::load(&path) {
        Ok(c) => (c, Status::Info("Editing the active crosshair".into())),
        Err(LoadError::Io(e)) if e.kind() == io::ErrorKind::NotFound => (
            presets::default(),
            Status::Info("No active crosshair yet: starting from the default preset".into()),
        ),
        Err(e) => (
            presets::default(),
            Status::Error(format!("Could not read {}: {e}", path.display())),
        ),
    }
}

impl Editor {
    pub fn new(placement: &Placement) -> (Editor, Task<Message>) {
        let (crosshair, status) = load_active();
        let color = edit::main_color(&crosshair).unwrap_or(SWATCHES[0]);
        let editor = Editor {
            applied: crosshair.clone(),
            name: crosshair.name.clone(),
            crosshair,
            color,
            hex: color.to_hex(),
            tool: Tool::Pencil,
            mirror: Mirror {
                horizontal: true,
                vertical: true,
            },
            history: History::default(),
            reframe: None,
            stroke: None,
            hover: None,
            grid_cache: Cache::new(),
            preview_cache: Cache::new(),
            entries: library::entries(),
            saved: None,
            confirm: None,
            backdrop: Backdrop::default(),
            live: false,
            overlay: Overlay::new(placement.args()),
            placement: describe(placement),
            status,
            scale_factor: 1.0,
        };
        let scale = window::oldest()
            .and_then(window::scale_factor)
            .map(Message::ScaleFactor);
        (editor, scale)
    }

    pub fn title(&self) -> String {
        let modified = if self.crosshair == self.applied {
            ""
        } else {
            " •"
        };
        format!("Reticle: {}{modified}", self.name_or_default())
    }

    fn name_or_default(&self) -> &str {
        let name = self.name.trim();
        if name.is_empty() { "Untitled" } else { name }
    }

    fn info(&mut self, message: impl Into<String>) {
        self.status = Status::Info(message.into());
    }

    fn error(&mut self, message: impl Into<String>) {
        self.status = Status::Error(message.into());
    }

    fn redraw(&self) {
        self.grid_cache.clear();
        self.preview_cache.clear();
    }

    fn edited(&mut self) {
        self.redraw();
        if self.live {
            self.write_active(false);
        }
    }

    /// Changes the drawing and ends any run of moves and resizes.
    fn change(&mut self, f: impl FnOnce(&mut Crosshair)) {
        self.reframe = None;
        self.apply(f);
    }

    fn apply(&mut self, f: impl FnOnce(&mut Crosshair)) {
        let before = self.crosshair.clone();
        f(&mut self.crosshair);
        if self.crosshair != before {
            self.history.record(before);
            self.edited();
        }
    }

    fn reframe(&mut self, width: u32, height: u32, dx: i64, dy: i64) {
        let frame = self
            .reframe
            .get_or_insert_with(|| Reframe::new(self.crosshair.clone()));
        let next = frame.apply(&self.crosshair, width, height, dx, dy);
        self.apply(|c| *c = next);
    }

    fn set_color(&mut self, color: Rgba) {
        self.color = color;
        self.hex = color.to_hex();
    }

    fn write_active(&mut self, announce: bool) {
        self.crosshair.name = self.name_or_default().to_owned();
        let path = match paths::active_crosshair() {
            Ok(path) => path,
            Err(e) => return self.error(format!("Could not find the active crosshair: {e}")),
        };
        match self.crosshair.save(&path) {
            Ok(()) => {
                self.applied = self.crosshair.clone();
                if announce {
                    let tail = if self.overlay.running() {
                        "the overlay shows it now"
                    } else {
                        "start the overlay to see it on screen"
                    };
                    self.info(format!("Applied {}: {tail}", self.crosshair.name));
                }
            }
            Err(e) => self.error(format!("Could not write {}: {e}", path.display())),
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Pick(entry) => match entry.load() {
                Ok(c) => {
                    self.saved = entry.saved_path().map(Path::to_path_buf);
                    self.confirm = None;
                    self.name.clone_from(&c.name);
                    if let Some(color) = edit::main_color(&c) {
                        self.set_color(color);
                    }
                    let loaded = match &self.saved {
                        Some(path) => file_label(path),
                        None => c.name.clone(),
                    };
                    self.change(|current| *current = c);
                    self.info(format!("Loaded {loaded}"));
                }
                Err(e) => self.error(e),
            },
            Message::Tool(tool) => self.tool = tool,
            Message::MirrorHorizontal(on) => self.mirror.horizontal = on,
            Message::MirrorVertical(on) => self.mirror.vertical = on,
            Message::Color(color) => self.set_color(color),
            Message::Red(r) => self.set_color(Rgba { r, ..self.color }),
            Message::Green(g) => self.set_color(Rgba { g, ..self.color }),
            Message::Blue(b) => self.set_color(Rgba { b, ..self.color }),
            Message::Alpha(a) => self.set_color(Rgba { a, ..self.color }),
            Message::Hex(text) => {
                if let Some(color) = Rgba::parse_hex(&text) {
                    self.color = color;
                }
                self.hex = text;
            }
            Message::Width(width) => self.reframe(width, self.crosshair.height(), 0, 0),
            Message::Height(height) => self.reframe(self.crosshair.width(), height, 0, 0),
            Message::Scale(scale) => self.apply(|c| c.set_scale(scale)),
            Message::Shift(dx, dy) => {
                let (w, h) = (self.crosshair.width(), self.crosshair.height());
                self.reframe(w, h, dx, dy);
            }
            Message::Clear => self.change(Crosshair::clear),
            Message::Undo | Message::Redo if self.stroke.is_some() => {}
            Message::Undo => {
                self.reframe = None;
                if self.history.undo(&mut self.crosshair) {
                    self.edited();
                }
            }
            Message::Redo => {
                self.reframe = None;
                if self.history.redo(&mut self.crosshair) {
                    self.edited();
                }
            }
            Message::StrokeStart { x, y, erase } => self.stroke_start(x, y, erase),
            Message::StrokeTo { x, y } => {
                self.hover = Some((x, y));
                if let Some(stroke) = &mut self.stroke {
                    edit::line(
                        &mut self.crosshair,
                        stroke.last,
                        (x, y),
                        stroke.color,
                        self.mirror,
                    );
                    stroke.last = (x, y);
                    self.redraw();
                }
            }
            Message::StrokeEnd => {
                if let Some(stroke) = self.stroke.take()
                    && self.crosshair != stroke.before
                {
                    self.history.record(stroke.before);
                    self.edited();
                }
            }
            Message::Hover(cell) => self.hover = cell,
            Message::Name(name) => {
                self.name = name;
                if matches!(self.confirm, Some(Confirm::Replace(_))) {
                    self.confirm = None;
                }
            }
            Message::Refresh => self.entries = library::entries(),
            Message::Save => self.save(),
            Message::Replace => {
                if let Some(Confirm::Replace(path)) = self.confirm.take() {
                    self.save_to(path);
                }
            }
            Message::Delete => self.confirm = Some(Confirm::Delete),
            Message::Cancel => self.confirm = None,
            Message::ConfirmDelete => {
                self.confirm = None;
                if let Some(path) = self.saved.take() {
                    let file = file_label(&path);
                    match library::delete(&path) {
                        Ok(()) => {
                            self.entries = library::entries();
                            self.info(format!("Deleted {file} from your crosshairs"));
                        }
                        Err(e) => {
                            self.saved = Some(path);
                            self.error(e);
                        }
                    }
                }
            }
            Message::Apply => self.write_active(true),
            Message::Revert => {
                let (crosshair, status) = load_active();
                self.name.clone_from(&crosshair.name);
                self.applied = crosshair.clone();
                self.change(|c| *c = crosshair);
                self.status = status;
            }
            Message::Live(on) => {
                self.live = on;
                if on {
                    self.write_active(true);
                }
            }
            Message::Backdrop(backdrop) => {
                self.backdrop = backdrop;
                self.preview_cache.clear();
            }
            Message::StartOverlay => match self.overlay.start() {
                Ok(()) if self.crosshair != self.applied => self
                    .info("Overlay started: it shows the applied crosshair until you press Apply"),
                Ok(()) => self.info("Overlay started"),
                Err(e) => self.error(e),
            },
            Message::StopOverlay => match self.overlay.stop() {
                Ok(()) => self.info("Overlay stopped"),
                Err(e) => self.error(e),
            },
            Message::Tick => self.overlay.poll(),
            Message::ScaleFactor(factor) => {
                self.scale_factor = factor;
                self.preview_cache.clear();
            }
        }
        Task::none()
    }

    fn stroke_start(&mut self, x: u32, y: u32, erase: bool) {
        let paint = if erase || self.tool == Tool::Eraser {
            Rgba::TRANSPARENT
        } else {
            self.color
        };
        match self.tool {
            Tool::Picker => {
                let picked = self.crosshair.get(x, y);
                if !erase && !picked.is_transparent() {
                    self.set_color(picked);
                    self.tool = Tool::Pencil;
                }
            }
            Tool::Fill => {
                let mirror = self.mirror;
                self.change(|c| edit::fill(c, x, y, paint, mirror));
            }
            Tool::Pencil | Tool::Eraser => {
                self.reframe = None;
                let before = self.crosshair.clone();
                edit::paint(&mut self.crosshair, x, y, paint, self.mirror);
                self.stroke = Some(Stroke {
                    last: (x, y),
                    color: paint,
                    before,
                });
                self.redraw();
            }
        }
    }

    fn save(&mut self) {
        let name = self.name.trim();
        if name.is_empty() {
            return self.error("Give the crosshair a name before saving it");
        }
        let path = match library::path_for(name) {
            Ok(path) => path,
            Err(e) => return self.error(e),
        };
        self.crosshair.name = name.to_owned();
        if self.saved.as_ref() != Some(&path) && library::replaces_another(&self.crosshair, &path) {
            self.info(format!(
                "{} already holds another crosshair",
                file_label(&path)
            ));
            self.confirm = Some(Confirm::Replace(path));
            return;
        }
        self.save_to(path);
    }

    fn save_to(&mut self, path: PathBuf) {
        self.confirm = None;
        match library::save(&self.crosshair, &path) {
            Ok(()) => {
                self.entries = library::entries();
                self.info(format!(
                    "Saved {} to your crosshairs as {}",
                    self.crosshair.name,
                    file_label(&path)
                ));
                self.saved = Some(path);
            }
            Err(e) => self.error(e),
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            keyboard::listen().filter_map(shortcut),
            time::every(Duration::from_secs(1)).map(|_| Message::Tick),
            event::listen_with(|event, _, _| match event {
                iced::Event::Window(window::Event::Rescaled(factor)) => {
                    Some(Message::ScaleFactor(factor))
                }
                _ => None,
            }),
        ])
    }

    pub fn view(&self) -> Element<'_, Message> {
        let grid = container(
            canvas(Grid {
                crosshair: &self.crosshair,
                cache: &self.grid_cache,
                mirror: self.mirror,
                scale_factor: self.scale_factor,
            })
            .width(Fill)
            .height(Fill),
        )
        .style(style::canvas_panel)
        .width(Fill)
        .height(Fill);

        let (w, h) = (self.crosshair.width(), self.crosshair.height());
        let position = match self.hover {
            Some((x, y)) => {
                let dx = i64::from(x) - i64::from(w / 2);
                let dy = i64::from(y) - i64::from(h / 2);
                format!("pixel {x}, {y}   ({dx:+}, {dy:+} from the aim point)")
            }
            None => "Left click paints, right click erases".into(),
        };
        let info = row![
            text(format!("{w} × {h}")).size(13),
            text(position).size(13).style(muted),
        ]
        .spacing(16);

        let left = column![grid, info].spacing(8).width(Fill).height(Fill);

        let sidebar = column![
            self.crosshair_section(),
            self.draw_section(),
            self.color_section(),
            self.grid_section(),
            self.preview_section(),
            self.overlay_section(),
        ]
        .spacing(18)
        .padding(16);

        let body = row![
            left,
            container(scrollable(sidebar).height(Fill))
                .style(style::panel)
                .width(350)
                .height(Fill),
        ]
        .spacing(12)
        .padding(12)
        .height(Fill);

        let status = match &self.status {
            Status::Info(message) => text(message.as_str()).size(13),
            Status::Error(message) => text(message.as_str()).size(13).style(text::danger),
        };
        let footer = container(
            row![
                status.width(Fill),
                text(SHORTCUTS)
                    .size(12)
                    .style(muted)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(12)
            .align_y(Center),
        )
        .padding([6, 14]);

        column![body, footer].into()
    }

    fn crosshair_section(&self) -> Element<'_, Message> {
        let mut content = column![
            pick_list(self.entries.as_slice(), None::<&Entry>, Message::Pick)
                .placeholder("Presets and saved crosshairs")
                .on_open(Message::Refresh)
                .width(Fill),
            row![
                text_input("Name", &self.name)
                    .on_input(Message::Name)
                    .on_submit(Message::Save),
                button("Save")
                    .on_press(Message::Save)
                    .style(button::secondary),
            ]
            .spacing(8),
        ]
        .spacing(8);
        let line = match (&self.confirm, &self.saved) {
            (Some(Confirm::Replace(path)), _) => Some(row![
                text(format!("Replace {}?", file_label(path)))
                    .size(13)
                    .width(Fill),
                button("Replace")
                    .style(button::danger)
                    .on_press(Message::Replace),
                button("Cancel")
                    .style(button::secondary)
                    .on_press(Message::Cancel),
            ]),
            (Some(Confirm::Delete), Some(path)) => Some(row![
                text(format!("Delete {}?", file_label(path)))
                    .size(13)
                    .width(Fill),
                button("Delete")
                    .style(button::danger)
                    .on_press(Message::ConfirmDelete),
                button("Keep")
                    .style(button::secondary)
                    .on_press(Message::Cancel),
            ]),
            (_, Some(path)) => Some(row![
                text(format!("Saved as {}", file_label(path)))
                    .size(12)
                    .style(muted)
                    .width(Fill),
                button("Delete")
                    .style(button::secondary)
                    .on_press(Message::Delete),
            ]),
            (_, None) => None,
        };
        if let Some(line) = line {
            content = content.push(line.spacing(8).align_y(Center));
        }
        section("Crosshair", content)
    }

    fn draw_section(&self) -> Element<'_, Message> {
        let tools = [
            (Tool::Pencil, "Pencil"),
            (Tool::Eraser, "Eraser"),
            (Tool::Fill, "Fill"),
            (Tool::Picker, "Pick"),
        ]
        .into_iter()
        .map(|(tool, label)| {
            button(text(label).width(Fill).align_x(Center))
                .width(Fill)
                .style(style::toggle(self.tool == tool))
                .on_press(Message::Tool(tool))
                .into()
        });
        section(
            "Draw",
            column![
                row(tools).spacing(6),
                column![
                    checkbox(self.mirror.horizontal)
                        .label("Mirror left and right")
                        .on_toggle(Message::MirrorHorizontal),
                    checkbox(self.mirror.vertical)
                        .label("Mirror up and down")
                        .on_toggle(Message::MirrorVertical),
                ]
                .spacing(6),
                row![
                    button(text("Undo").width(Fill).align_x(Center))
                        .width(Fill)
                        .style(button::secondary)
                        .on_press_maybe(self.history.can_undo().then_some(Message::Undo)),
                    button(text("Redo").width(Fill).align_x(Center))
                        .width(Fill)
                        .style(button::secondary)
                        .on_press_maybe(self.history.can_redo().then_some(Message::Redo)),
                    button(text("Clear").width(Fill).align_x(Center))
                        .width(Fill)
                        .style(button::danger)
                        .on_press_maybe((!self.crosshair.is_blank()).then_some(Message::Clear)),
                ]
                .spacing(6),
            ]
            .spacing(10),
        )
    }

    fn color_section(&self) -> Element<'_, Message> {
        let swatch = |c: Rgba| -> Element<'_, Message> {
            button(space().width(20).height(20))
                .padding(0)
                .style(style::swatch(c, c == self.color))
                .on_press(Message::Color(c))
                .into()
        };
        let in_use = edit::colors(&self.crosshair);
        let mut content: Column<'_, Message> =
            column![row(SWATCHES.iter().copied().map(swatch)).spacing(6)].spacing(8);
        if !in_use.is_empty() {
            content = content.push(
                row![
                    text("In use").size(12).style(muted).width(44),
                    row(in_use.into_iter().take(9).map(swatch)).spacing(6)
                ]
                .spacing(4)
                .align_y(Center),
            );
        }
        let channel = |label: &'static str,
                       value: u8,
                       on_change: fn(u8) -> Message|
         -> Element<'_, Message> {
            row![
                text(label).size(13).width(14),
                slider(0..=255u8, value, on_change),
                text(value.to_string())
                    .size(13)
                    .width(30)
                    .align_x(iced::Right),
            ]
            .spacing(8)
            .align_y(Center)
            .into()
        };
        content = content
            .push(
                row![
                    button(space().width(36).height(28))
                        .padding(0)
                        .style(style::swatch(self.color, false)),
                    text_input("#rrggbbaa", &self.hex).on_input(Message::Hex),
                ]
                .spacing(8)
                .align_y(Center),
            )
            .push(channel("R", self.color.r, Message::Red))
            .push(channel("G", self.color.g, Message::Green))
            .push(channel("B", self.color.b, Message::Blue))
            .push(channel("A", self.color.a, Message::Alpha));
        section("Color", content)
    }

    fn grid_section(&self) -> Element<'_, Message> {
        let c = &self.crosshair;
        let (pw, ph) = (c.width() * c.scale(), c.height() * c.scale());
        let parity = Parity::of(c);
        let mut label = parity.label().to_owned();
        label[..1].make_ascii_uppercase();
        section(
            "Grid",
            column![
                stepper("Width", c.width(), 1, MAX_SIZE, Message::Width),
                stepper("Height", c.height(), 1, MAX_SIZE, Message::Height),
                stepper("Pixel size", c.scale(), 1, MAX_SCALE, Message::Scale),
                row![
                    text("Move").size(13).width(Fill),
                    small_button("←", Message::Shift(-1, 0)),
                    small_button("↑", Message::Shift(0, -1)),
                    small_button("↓", Message::Shift(0, 1)),
                    small_button("→", Message::Shift(1, 0)),
                ]
                .spacing(4)
                .align_y(Center),
                text(format!(
                    "{pw} × {ph} screen pixels. The green lines cross at the aim point."
                ))
                .size(12)
                .style(muted),
                text(format!("{label}: {}.", parity.advice()))
                    .size(12)
                    .style(muted),
            ]
            .spacing(8),
        )
    }

    fn preview_section(&self) -> Element<'_, Message> {
        let backdrops = Backdrop::ALL.into_iter().map(|b| {
            button(text(b.label()).size(13).width(Fill).align_x(Center))
                .width(Fill)
                .style(style::toggle(self.backdrop == b))
                .on_press(Message::Backdrop(b))
                .into()
        });
        section(
            "Actual size",
            column![
                container(
                    canvas(Preview {
                        crosshair: &self.crosshair,
                        cache: &self.preview_cache,
                        backdrop: self.backdrop,
                        scale_factor: self.scale_factor,
                    })
                    .width(Fill)
                    .height(140),
                )
                .style(style::canvas_panel)
                .padding(1),
                row(backdrops).spacing(6),
            ]
            .spacing(8),
        )
    }

    fn overlay_section(&self) -> Element<'_, Message> {
        let running = self.overlay.running();
        let state = if running {
            text("● Overlay running").style(text::success)
        } else {
            text("○ Overlay stopped").style(muted)
        };
        let toggle = if running {
            button("Stop")
                .style(button::secondary)
                .on_press(Message::StopOverlay)
        } else {
            button("Start")
                .style(button::secondary)
                .on_press(Message::StartOverlay)
        };
        let modified = self.crosshair != self.applied;
        let placement = self
            .placement
            .as_deref()
            .map(|placement| text(placement).size(12).style(muted));
        section(
            "Overlay",
            column![
                row![state.size(13), space::horizontal(), toggle].align_y(Center),
                placement,
                checkbox(self.live)
                    .label("Apply every change right away")
                    .on_toggle(Message::Live),
                row![
                    button(text("Revert").width(Fill).align_x(Center))
                        .width(Fill)
                        .style(button::secondary)
                        .on_press_maybe(modified.then_some(Message::Revert)),
                    button(
                        text(if modified { "Apply •" } else { "Apply" })
                            .width(Fill)
                            .align_x(Center)
                    )
                    .width(Fill)
                    .style(button::primary)
                    .on_press(Message::Apply),
                ]
                .spacing(6),
            ]
            .spacing(10),
        )
    }
}

/// Where the overlay starts, when the editor was given placement options.
fn describe(placement: &Placement) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(output) = &placement.output {
        parts.push(format!("on {output}"));
    }
    for (offset, forward, back) in [
        (placement.offset_x, "right", "left"),
        (placement.offset_y, "down", "up"),
    ] {
        if offset != 0 {
            let side = if offset > 0 { forward } else { back };
            parts.push(format!("{} px {side}", offset.unsigned_abs()));
        }
    }
    if placement.center == Lean::UpLeft {
        parts.push("centered up and left".into());
    }
    (!parts.is_empty()).then(|| format!("Starts {}", parts.join(", ")))
}

fn file_label(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn muted(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(Color {
            a: 0.6,
            ..theme.palette().text
        }),
    }
}

fn section<'a>(title: &'a str, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    column![text(title).size(12).style(muted), content.into()]
        .spacing(8)
        .into()
}

fn small_button(label: &str, message: Message) -> Element<'_, Message> {
    button(text(label).size(13).width(18).align_x(Center))
        .padding([4, 6])
        .style(button::secondary)
        .on_press(message)
        .into()
}

fn stepper(
    label: &str,
    value: u32,
    min: u32,
    max: u32,
    on_change: fn(u32) -> Message,
) -> Element<'_, Message> {
    row![
        text(label).size(13).width(Fill),
        button(text("−").size(13).width(18).align_x(Center))
            .padding([4, 6])
            .style(button::secondary)
            .on_press_maybe((value > min).then(|| on_change(value - 1))),
        text(value.to_string()).size(13).width(36).align_x(Center),
        button(text("+").size(13).width(18).align_x(Center))
            .padding([4, 6])
            .style(button::secondary)
            .on_press_maybe((value < max).then(|| on_change(value + 1))),
    ]
    .spacing(4)
    .align_y(Center)
    .into()
}

fn shortcut(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    let ctrl = modifiers.command();
    match key.as_ref() {
        Key::Character(c) => match (c.to_lowercase().as_str(), ctrl, modifiers.shift()) {
            ("z", true, false) => Some(Message::Undo),
            ("z", true, true) | ("y", true, _) => Some(Message::Redo),
            ("s", true, _) => Some(Message::Apply),
            ("b", false, _) => Some(Message::Tool(Tool::Pencil)),
            ("e", false, _) => Some(Message::Tool(Tool::Eraser)),
            ("g", false, _) => Some(Message::Tool(Tool::Fill)),
            ("i", false, _) => Some(Message::Tool(Tool::Picker)),
            _ => None,
        },
        Key::Named(Named::ArrowLeft) => Some(Message::Shift(-1, 0)),
        Key::Named(Named::ArrowRight) => Some(Message::Shift(1, 0)),
        Key::Named(Named::ArrowUp) => Some(Message::Shift(0, -1)),
        Key::Named(Named::ArrowDown) => Some(Message::Shift(0, 1)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_the_placement() {
        assert_eq!(describe(&Placement::default()), None);
        let placement = Placement {
            output: Some("DP-1".into()),
            offset_x: 3,
            offset_y: -2,
            center: Lean::UpLeft,
        };
        assert_eq!(
            describe(&placement).as_deref(),
            Some("Starts on DP-1, 3 px right, 2 px up, centered up and left")
        );
    }
}
