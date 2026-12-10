/* SPDX-License-Identifier: MIT
 * Copyright (C) 2026 Jaxxen
 */

use std::collections::{BTreeMap, HashMap};
use std::fmt::{self, Write as _};
use std::fs;
use std::io::{self, Read, Write as _};
use std::path::Path;

use kdl::{KdlDocument, KdlNode, KdlValue};

pub const MAX_SIZE: u32 = 128;
pub const MAX_SCALE: u32 = 16;
/// Far above the largest valid file, so a wrong path cannot fill memory.
const MAX_FILE_BYTES: u64 = 4 << 20;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const TRANSPARENT: Rgba = Rgba::new(0, 0, 0, 0);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Rgba { r, g, b, a }
    }

    pub const fn opaque(r: u8, g: u8, b: u8) -> Self {
        Rgba::new(r, g, b, 255)
    }

    pub fn is_transparent(self) -> bool {
        self.a == 0
    }

    /// Accepts `rgb`, `rgba`, `rrggbb` and `rrggbbaa`, with or without a leading `#`.
    pub fn parse_hex(text: &str) -> Option<Rgba> {
        let hex = text.trim().strip_prefix('#').unwrap_or(text.trim());
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let nibble = |i: usize| u8::from_str_radix(&hex[i..=i], 16).ok().map(|v| v * 17);
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        match hex.len() {
            3 => Some(Rgba::opaque(nibble(0)?, nibble(1)?, nibble(2)?)),
            4 => Some(Rgba::new(nibble(0)?, nibble(1)?, nibble(2)?, nibble(3)?)),
            6 => Some(Rgba::opaque(byte(0)?, byte(2)?, byte(4)?)),
            8 => Some(Rgba::new(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
            _ => None,
        }
    }

    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }

    /// The pixel as `wl_shm` `ARGB8888` bytes: premultiplied and little-endian.
    pub fn to_argb8888(self) -> [u8; 4] {
        let premultiply = |c: u8| ((u16::from(c) * u16::from(self.a) + 127) / 255) as u8;
        [
            premultiply(self.b),
            premultiply(self.g),
            premultiply(self.r),
            self.a,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatError(String);

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FormatError {}

#[derive(Debug)]
pub enum LoadError {
    Io(io::Error),
    Format(FormatError),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Io(e) => e.fmt(f),
            LoadError::Format(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for LoadError {}

/// A crosshair: a grid of pixels whose middle pixel is the aim point.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Crosshair {
    pub name: String,
    scale: u32,
    width: u32,
    height: u32,
    pixels: Vec<Rgba>,
}

const TRANSPARENT: char = '.';
const PALETTE_KEYS: &str =
    "#o+x*@%&=ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnpqrstuvwyz0123456789!$()-/:;<>?[]^_{|}~";

fn palette_keys() -> impl Iterator<Item = char> {
    PALETTE_KEYS.chars().chain(
        (0x00C0..)
            .filter_map(char::from_u32)
            .filter(|c| c.is_alphabetic()),
    )
}

/// Code points a KDL document cannot contain literally: controls, line separators, the byte
/// order mark and the bidirectional formatting characters.
fn kdl_disallowed(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{2028}'
                | '\u{2029}'
                | '\u{FEFF}'
                | '\u{200E}'
                | '\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2066}'..='\u{2069}'
        )
}

fn kdl_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if kdl_disallowed(c) => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn kdl_key(key: char) -> String {
    if key.is_ascii_alphabetic() {
        key.to_string()
    } else {
        kdl_string(&key.to_string())
    }
}

fn line_of(text: &str, offset: usize) -> usize {
    let before = &text.as_bytes()[..offset.min(text.len())];
    before.iter().filter(|&&b| b == b'\n').count() + 1
}

/// The node's one argument, for nodes that take nothing else.
fn sole_value(node: &KdlNode) -> Option<&KdlValue> {
    match node.entries() {
        [entry] if entry.name().is_none() && node.children().is_none() => Some(entry.value()),
        _ => None,
    }
}

impl Crosshair {
    pub fn new(name: impl Into<String>, width: u32, height: u32) -> Self {
        let width = width.clamp(1, MAX_SIZE);
        let height = height.clamp(1, MAX_SIZE);
        Crosshair {
            name: name.into(),
            scale: 1,
            width,
            height,
            pixels: vec![Rgba::TRANSPARENT; (width * height) as usize],
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn scale(&self) -> u32 {
        self.scale
    }

    pub fn set_scale(&mut self, scale: u32) {
        self.scale = scale.clamp(1, MAX_SCALE);
    }

    pub fn pixels(&self) -> &[Rgba] {
        &self.pixels
    }

    pub fn get(&self, x: u32, y: u32) -> Rgba {
        if x < self.width && y < self.height {
            self.pixels[(y * self.width + x) as usize]
        } else {
            Rgba::TRANSPARENT
        }
    }

    /// Sets a pixel. Any fully transparent color is stored as the one transparent value, so
    /// invisible pixels never differ.
    pub fn set(&mut self, x: u32, y: u32, color: Rgba) {
        if x < self.width && y < self.height {
            self.pixels[(y * self.width + x) as usize] = if color.is_transparent() {
                Rgba::TRANSPARENT
            } else {
                color
            };
        }
    }

    pub fn is_blank(&self) -> bool {
        self.pixels.iter().all(|p| p.is_transparent())
    }

    pub fn clear(&mut self) {
        self.pixels.fill(Rgba::TRANSPARENT);
    }

    /// A copy on a `width` × `height` grid, keeping the middle pixel where it was and then
    /// moving every pixel by `(dx, dy)`. Pixels that end up outside the grid are dropped.
    pub fn reframed(&self, width: u32, height: u32, dx: i64, dy: i64) -> Crosshair {
        let mut out = Crosshair::new(self.name.clone(), width, height);
        out.scale = self.scale;
        let ox = i64::from(out.width / 2) - i64::from(self.width / 2) + dx;
        let oy = i64::from(out.height / 2) - i64::from(self.height / 2) + dy;
        out.blit(self, ox, oy);
        out
    }

    /// Resizes the grid, keeping the middle pixel where it was.
    pub fn resize(&mut self, width: u32, height: u32) {
        *self = self.reframed(width, height, 0, 0);
    }

    /// Moves every pixel by `(dx, dy)`, dropping the ones that leave the grid.
    pub fn shift(&mut self, dx: i64, dy: i64) {
        *self = self.reframed(self.width, self.height, dx, dy);
    }

    fn blit(&mut self, source: &Crosshair, dx: i64, dy: i64) {
        for y in 0..source.height {
            for x in 0..source.width {
                let (tx, ty) = (i64::from(x) + dx, i64::from(y) + dy);
                if (0..i64::from(self.width)).contains(&tx)
                    && (0..i64::from(self.height)).contains(&ty)
                {
                    self.set(tx as u32, ty as u32, source.get(x, y));
                }
            }
        }
    }

    pub fn parse(text: &str) -> Result<Crosshair, FormatError> {
        let document = KdlDocument::parse_v2(text).map_err(|e| {
            let Some(diagnostic) = e.diagnostics.first() else {
                return FormatError("this is not valid KDL".to_owned());
            };
            let line = line_of(text, diagnostic.span.offset());
            let mut message = format!(
                "line {line}: {}",
                diagnostic
                    .message
                    .as_deref()
                    .unwrap_or("this is not valid KDL")
            );
            let source = text.lines().nth(line - 1).unwrap_or_default();
            if source
                .split('"')
                .step_by(2)
                .any(|unquoted| unquoted.contains('#'))
            {
                message.push_str(
                    " (keys and colors that start with # need quotes, like \"#\" \"#00ff00\")",
                );
            }
            FormatError(message)
        })?;
        let at = |node: &KdlNode, message: String| {
            FormatError(format!(
                "line {}: {message}",
                line_of(text, node.span().offset())
            ))
        };

        let mut name: Option<String> = None;
        let mut scale: Option<u32> = None;
        let mut palette: Option<BTreeMap<char, Rgba>> = None;
        let mut grid: Option<(&KdlNode, &str)> = None;

        for node in document.nodes() {
            let key = node.name().value();
            let repeated = match key {
                "name" => name.is_some(),
                "scale" => scale.is_some(),
                "palette" => palette.is_some(),
                "pixels" => grid.is_some(),
                _ => return Err(at(node, format!("unknown node `{key}`"))),
            };
            if repeated {
                return Err(at(node, format!("`{key}` appears more than once")));
            }
            match key {
                "name" => {
                    let value = sole_value(node).and_then(KdlValue::as_string);
                    let value = value.ok_or_else(|| at(node, "`name` takes one string".into()))?;
                    name = Some(value.to_owned());
                }
                "scale" => {
                    let value = sole_value(node).and_then(KdlValue::as_integer);
                    let value =
                        value.ok_or_else(|| at(node, "`scale` takes one integer".into()))?;
                    if !(1..=i128::from(MAX_SCALE)).contains(&value) {
                        return Err(at(
                            node,
                            format!("scale {value} must be between 1 and {MAX_SCALE}"),
                        ));
                    }
                    scale = Some(value as u32);
                }
                "palette" => {
                    let entries = match (node.entries(), node.children()) {
                        ([], children) => children.map(KdlDocument::nodes).unwrap_or_default(),
                        _ => return Err(at(node, "`palette` takes only child nodes".into())),
                    };
                    let mut colors = BTreeMap::new();
                    for entry in entries {
                        let key = entry.name().value();
                        let mut chars = key.chars();
                        let (Some(c), None) = (chars.next(), chars.next()) else {
                            return Err(at(
                                entry,
                                format!("palette key {key:?} must be a single character"),
                            ));
                        };
                        if c == TRANSPARENT || c.is_whitespace() {
                            return Err(at(
                                entry,
                                format!("palette key {key:?} cannot be a color"),
                            ));
                        }
                        let value = sole_value(entry).and_then(KdlValue::as_string);
                        let value = value.ok_or_else(|| {
                            at(entry, format!("palette key {key:?} takes one quoted color"))
                        })?;
                        let mut color = Rgba::parse_hex(value).ok_or_else(|| {
                            at(
                                entry,
                                format!("palette color {value:?} for {key:?} is not a hex color"),
                            )
                        })?;
                        if color.is_transparent() {
                            color = Rgba::TRANSPARENT;
                        }
                        if colors.insert(c, color).is_some() {
                            return Err(at(
                                entry,
                                format!("palette key {key:?} appears more than once"),
                            ));
                        }
                    }
                    palette = Some(colors);
                }
                _ => {
                    let value = sole_value(node).and_then(KdlValue::as_string);
                    let value =
                        value.ok_or_else(|| at(node, "`pixels` takes one string".into()))?;
                    grid = Some((node, value));
                }
            }
        }

        let Some((pixels_node, rows)) = grid else {
            return Err(FormatError("the file has no `pixels`".into()));
        };
        let palette = palette.unwrap_or_default();
        let rows: Vec<&str> = rows
            .split('\n')
            .map(|row| row.strip_suffix('\r').unwrap_or(row))
            .collect();
        let height = rows.len();
        let width = rows.first().map_or(0, |row| row.chars().count());
        let max = MAX_SIZE as usize;
        if !(1..=max).contains(&width) || !(1..=max).contains(&height) {
            return Err(at(
                pixels_node,
                format!(
                    "the grid is {width}x{height}; both sides must be between 1 and {MAX_SIZE}"
                ),
            ));
        }

        let mut pixels = Vec::with_capacity(width * height);
        for (y, row) in rows.iter().enumerate() {
            let count = row.chars().count();
            if count != width {
                return Err(at(
                    pixels_node,
                    format!(
                        "row {} has {count} pixels, but the first row has {width}",
                        y + 1
                    ),
                ));
            }
            for c in row.chars() {
                if c == TRANSPARENT {
                    pixels.push(Rgba::TRANSPARENT);
                } else if let Some(color) = palette.get(&c) {
                    pixels.push(*color);
                } else if c.is_whitespace() {
                    return Err(at(
                        pixels_node,
                        format!("row {} has a space; use . for transparent pixels", y + 1),
                    ));
                } else {
                    return Err(at(
                        pixels_node,
                        format!("row {} uses {c:?}, which is not in the palette", y + 1),
                    ));
                }
            }
        }

        Ok(Crosshair {
            name: name.unwrap_or_default(),
            scale: scale.unwrap_or(1),
            width: width as u32,
            height: height as u32,
            pixels,
        })
    }

    pub fn to_kdl(&self) -> String {
        let mut keys: Vec<(Rgba, char)> = Vec::new();
        let mut known: HashMap<Rgba, char> = HashMap::new();
        let mut unused = palette_keys();
        let mut key_of = |color: Rgba| -> char {
            if color.is_transparent() {
                return TRANSPARENT;
            }
            *known.entry(color).or_insert_with(|| {
                let c = unused.next().expect("enough letters for any grid");
                keys.push((color, c));
                c
            })
        };

        let rows: Vec<String> = self
            .pixels
            .chunks(self.width as usize)
            .map(|row| row.iter().map(|&p| key_of(p)).collect())
            .collect();

        let mut out = String::new();
        let _ = writeln!(out, "name {}", kdl_string(&self.name));
        let _ = writeln!(out, "scale {}", self.scale);
        if !keys.is_empty() {
            out.push_str("palette {\n");
            for (color, c) in keys {
                let _ = writeln!(out, "    {} \"{}\"", kdl_key(c), color.to_hex());
            }
            out.push_str("}\n");
        }
        out.push_str("pixels \"\"\"\n");
        for row in rows {
            let _ = writeln!(out, "    {row}");
        }
        out.push_str("    \"\"\"\n");
        out
    }

    pub fn load(path: &Path) -> Result<Crosshair, LoadError> {
        let mut text = String::new();
        fs::File::open(path)
            .and_then(|file| file.take(MAX_FILE_BYTES + 1).read_to_string(&mut text))
            .map_err(LoadError::Io)?;
        if text.len() as u64 > MAX_FILE_BYTES {
            return Err(LoadError::Format(FormatError(format!(
                "the file is larger than {} MiB, far more than any crosshair needs",
                MAX_FILE_BYTES >> 20
            ))));
        }
        Crosshair::parse(&text).map_err(LoadError::Format)
    }

    /// Writes the crosshair through a temporary file, so readers never see half of it.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(format!(".{}.tmp", std::process::id()));
        let tmp = Path::new(&tmp);
        let result = (|| {
            let mut file = fs::File::create(tmp)?;
            file.write_all(self.to_kdl().as_bytes())?;
            file.sync_all()?;
            fs::rename(tmp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREEN: Rgba = Rgba::opaque(0, 255, 0);

    #[test]
    fn hex_forms() {
        assert_eq!(Rgba::parse_hex("#0f0"), Some(GREEN));
        assert_eq!(Rgba::parse_hex("00ff00"), Some(GREEN));
        assert_eq!(
            Rgba::parse_hex("#00ff0080"),
            Some(Rgba::new(0, 255, 0, 0x80))
        );
        assert_eq!(Rgba::parse_hex("#0f08"), Some(Rgba::new(0, 255, 0, 0x88)));
        assert_eq!(Rgba::parse_hex("#00ff0"), None);
        assert_eq!(Rgba::parse_hex("#gg0000"), None);
        assert_eq!(Rgba::parse_hex("#ä0"), None);
        assert_eq!(GREEN.to_hex(), "#00ff00");
        assert_eq!(Rgba::new(1, 2, 3, 4).to_hex(), "#01020304");
    }

    #[test]
    fn premultiplies() {
        assert_eq!(
            Rgba::new(255, 128, 0, 255).to_argb8888(),
            [0, 128, 255, 255]
        );
        assert_eq!(
            Rgba::new(255, 255, 255, 128).to_argb8888(),
            [128, 128, 128, 128]
        );
        assert_eq!(Rgba::TRANSPARENT.to_argb8888(), [0, 0, 0, 0]);
    }

    #[test]
    fn parses_grid_and_palette() {
        let c = Crosshair::parse(
            r##"
            /* A comment. */
            name "T"
            scale 2
            palette {
                "#" "#00ff00"
                o "#ff000080"
            }
            pixels """
                .#.
                #o#
                .#.
                """
            "##,
        )
        .unwrap();
        assert_eq!((c.width(), c.height(), c.scale()), (3, 3, 2));
        assert_eq!(c.name, "T");
        assert_eq!(c.get(1, 0), GREEN);
        assert_eq!(c.get(1, 1), Rgba::new(255, 0, 0, 0x80));
        assert_eq!(c.get(0, 2), Rgba::TRANSPARENT);
        assert_eq!(c.get(9, 9), Rgba::TRANSPARENT);
        let single = Crosshair::parse(r#"pixels ".""#).unwrap();
        assert_eq!((single.width(), single.height(), single.scale()), (1, 1, 1));
    }

    #[test]
    fn rejects_bad_files() {
        let err = |text: &str| Crosshair::parse(text).unwrap_err().to_string();
        let grid = |rows: &str| format!("pixels \"\"\"\n{rows}\n\"\"\"");
        assert!(err(&grid("..\n...")).contains("row 2 has 3 pixels"));
        assert!(err(&grid("x")).contains("not in the palette"));
        assert!(err(&grid(". \n..")).contains("row 1 has a space; use . for transparent"));
        assert!(err(r#"pixels """#).contains("between 1 and"));
        assert!(err("name \"x\"").contains("no `pixels`"));
        assert!(err("palette {\n    xy \"#fff\"\n}\npixels \".\"").contains("single character"));
        assert!(
            err("palette {\n    \".\" \"#fff\"\n}\npixels \".\"").contains("cannot be a color")
        );
        assert!(err("palette {\n    x red\n}\npixels \"x\"").contains("hex color"));
        assert!(
            err("palette {\n    x \"#fff\"\n    x \"#000\"\n}\npixels \"x\"")
                .contains("more than once")
        );
        assert!(err("scale 0\npixels \".\"").contains("scale 0"));
        assert!(err("scale \"2\"\npixels \".\"").contains("one integer"));
        assert!(err("colour 1\npixels \".\"").contains("unknown node `colour`"));
        assert!(
            err("name a\nname b\npixels \".\"")
                .starts_with("line 2: `name` appears more than once")
        );
        assert!(err("name \"x\"\npixels \".").starts_with("line "));
        assert!(err("palette {\n    # \"#fff\"\n}\npixels \".\"").contains("need quotes"));
        assert!(err("palette {\n    k #fff\n}\npixels \"k\"").contains("need quotes"));
    }

    #[test]
    fn writes_a_readable_file() {
        let mut c = Crosshair::new("Dot", 3, 2);
        c.set(1, 0, GREEN);
        c.set(1, 1, Rgba::new(0, 0, 0, 128));
        assert_eq!(
            c.to_kdl(),
            "name \"Dot\"\nscale 1\npalette {\n    \"#\" \"#00ff00\"\n    o \"#00000080\"\n}\npixels \"\"\"\n    .#.\n    .o.\n    \"\"\"\n"
        );
    }

    #[test]
    fn round_trips() {
        let mut c = Crosshair::new("Quote \" and \\ slash,\ttab", 5, 4);
        c.set_scale(3);
        c.set(0, 0, GREEN);
        c.set(4, 3, Rgba::new(10, 20, 30, 40));
        c.set(2, 1, GREEN);
        let text = c.to_kdl();
        assert_eq!(Crosshair::parse(&text).unwrap(), c);
        assert_eq!(
            Crosshair::parse(&Crosshair::new("blank", 2, 2).to_kdl())
                .unwrap()
                .width(),
            2
        );
    }

    #[test]
    fn palette_keys_are_distinct() {
        let keys: Vec<char> = palette_keys()
            .take((MAX_SIZE * MAX_SIZE) as usize)
            .collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), keys.len());
        assert!(
            keys.iter()
                .all(|c| *c != TRANSPARENT && !c.is_whitespace() && *c != '"' && *c != '\\')
        );
    }

    #[test]
    fn round_trips_many_colors() {
        let mut c = Crosshair::new("many", 32, 32);
        for i in 0..1024u32 {
            c.set(
                i % 32,
                i / 32,
                Rgba::new((i % 256) as u8, (i / 256) as u8, 7, 255),
            );
        }
        assert_eq!(Crosshair::parse(&c.to_kdl()).unwrap(), c);
    }

    #[test]
    fn resize_keeps_the_middle() {
        let mut c = Crosshair::new("", 5, 5);
        c.set(2, 2, GREEN);
        c.resize(7, 3);
        assert_eq!((c.width(), c.height()), (7, 3));
        assert_eq!(c.get(3, 1), GREEN);
        c.resize(1, 1);
        assert_eq!(c.get(0, 0), GREEN);
        c.resize(4, 4);
        assert_eq!(c.get(2, 2), GREEN);
    }

    #[test]
    fn shift_drops_pixels_that_leave() {
        let mut c = Crosshair::new("", 3, 3);
        c.set(2, 2, GREEN);
        c.set(0, 0, GREEN);
        c.shift(1, 0);
        assert_eq!(c.get(1, 0), GREEN);
        assert_eq!(c.pixels().iter().filter(|p| !p.is_transparent()).count(), 1);
    }

    #[test]
    fn reframed_combines_resize_and_shift() {
        let mut c = Crosshair::new("named", 5, 5);
        c.set_scale(2);
        c.set(2, 2, GREEN);
        let r = c.reframed(7, 3, 1, -1);
        assert_eq!(
            (r.width(), r.height(), r.scale(), r.name.as_str()),
            (7, 3, 2, "named")
        );
        assert_eq!(r.get(4, 0), GREEN);
        assert!(c.reframed(5, 5, 3, 0).is_blank());
    }

    #[test]
    fn invisible_colors_are_all_the_same() {
        let mut c = Crosshair::new("", 2, 1);
        c.set(0, 0, Rgba::new(255, 0, 0, 0));
        assert_eq!(c.get(0, 0), Rgba::TRANSPARENT);
        let parsed = Crosshair::parse(
            "palette {\n    r \"#ff000000\"\n    g \"#00ff00\"\n}\npixels \"rg.\"",
        )
        .unwrap();
        assert_eq!(parsed.get(0, 0), Rgba::TRANSPARENT);
        assert_eq!(parsed.get(2, 0), Rgba::TRANSPARENT);
        assert_eq!(Crosshair::parse(&parsed.to_kdl()).unwrap(), parsed);
    }

    #[test]
    fn names_with_forbidden_code_points_round_trip() {
        let mut c = Crosshair::new(
            "ltr\u{200E} rtl\u{202E} line\u{2028} bom\u{FEFF} nel\u{85}",
            1,
            1,
        );
        c.set(0, 0, GREEN);
        assert_eq!(Crosshair::parse(&c.to_kdl()).unwrap(), c);
    }

    #[test]
    fn accepts_windows_line_endings() {
        let text = "palette {\r\n    g \"#00ff00\"\r\n}\r\npixels \"\"\"\r\n    .g.\r\n    g.g\r\n    \"\"\"\r\n";
        let c = Crosshair::parse(text).unwrap();
        assert_eq!((c.width(), c.height()), (3, 2));
        assert_eq!(c.get(1, 0), GREEN);
    }

    #[test]
    fn refuses_huge_files() {
        let dir = std::env::temp_dir().join(format!("reticle-huge-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("huge.kdl");
        fs::write(&path, vec![b' '; (MAX_FILE_BYTES + 1) as usize]).unwrap();
        assert!(
            Crosshair::load(&path)
                .unwrap_err()
                .to_string()
                .contains("larger than")
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saves_atomically() {
        let dir = std::env::temp_dir().join(format!("reticle-test-{}", std::process::id()));
        let path = dir.join("nested").join("c.kdl");
        let mut c = Crosshair::new("saved", 2, 2);
        c.set(1, 1, GREEN);
        c.save(&path).unwrap();
        assert_eq!(Crosshair::load(&path).unwrap(), c);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
