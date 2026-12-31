//! The name and icon of an app, read from its APK on the phone: the binary manifest, the resource table and the icon,
//! which is a picture or, today mostly, layers of vector drawings. The icon becomes one SVG for the page.

use std::collections::HashMap;

type Table<'a> = HashMap<u32, Vec<Value<'a>>>;

fn u16_at(data: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn u32_at(data: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// A chunk: its type, where its content starts, and its bytes.
fn chunk(data: &[u8], at: usize) -> Option<(usize, usize, &[u8])> {
    let size = u32_at(data, at + 4)?;
    if size < 8 {
        return None;
    }
    let whole = data.get(at..at.checked_add(size)?)?;
    Some((u16_at(data, at)?, u16_at(data, at + 2)?, whole))
}

/// The strings of a string pool chunk, taken apart only when asked for: a big app has a hundred thousand.
struct Pool<'a> {
    data: &'a [u8],
    count: usize,
    start: usize,
    utf8: bool,
}

impl<'a> Pool<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        Some(Self {
            data,
            count: u32_at(data, 8)?,
            start: u32_at(data, 20)?,
            utf8: u32_at(data, 16)? & 256 != 0,
        })
    }

    fn get(&self, index: usize) -> Option<String> {
        if index >= self.count {
            return None;
        }
        let mut at = self.start + u32_at(self.data, 28 + index * 4)?;
        if self.utf8 {
            // The length in letters, then in bytes; each takes two bytes above 127.
            at += if self.data.get(at)? & 0x80 != 0 { 2 } else { 1 };
            let first = *self.data.get(at)? as usize;
            let (length, skip) = if first & 0x80 != 0 {
                ((first & 0x7f) << 8 | *self.data.get(at + 1)? as usize, 2)
            } else {
                (first, 1)
            };
            let text = self.data.get(at + skip..at + skip + length)?;
            return Some(String::from_utf8_lossy(text).into_owned());
        }
        let first = u16_at(self.data, at)?;
        let (length, skip) = if first & 0x8000 != 0 {
            ((first & 0x7fff) << 16 | u16_at(self.data, at + 2)?, 4)
        } else {
            (first, 2)
        };
        let text = self.data.get(at + skip..at + skip + length * 2)?;
        let units: Vec<u16> = text
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        Some(String::from_utf16_lossy(&units))
    }
}

// ---- Resource table

struct Value<'a> {
    language: &'a [u8],
    density: usize,
    version: usize,
    kind: u8,
    data: u32,
}

pub struct Resources<'a> {
    strings: Pool<'a>,
    values: Table<'a>,
}

impl<'a> Resources<'a> {
    /// The app's own package only (id 0x7f); libraries and the system's are not needed.
    pub fn new(data: &'a [u8]) -> Option<Self> {
        let (kind, header, whole) = chunk(data, 0)?;
        if kind != 2 {
            return None;
        }
        let mut strings = None;
        let mut values = Table::new();
        let mut at = header;
        while let Some((kind, header, part)) = chunk(whole, at) {
            match kind {
                1 if strings.is_none() => strings = Pool::new(part),
                0x200 => Self::package(part, header, &mut values),
                _ => {}
            }
            at += part.len();
        }
        Some(Self {
            strings: strings?,
            values,
        })
    }

    fn package(data: &'a [u8], header: usize, values: &mut Table<'a>) {
        let Some(package) = u32_at(data, 8) else {
            return;
        };
        let mut at = header;
        while let Some((kind, header, part)) = chunk(data, at) {
            if kind == 0x201 {
                let _ = Self::entries(part, header, package as u32, values);
            }
            at += part.len();
        }
    }

    fn entries(data: &'a [u8], header: usize, package: u32, values: &mut Table<'a>) -> Option<()> {
        let (id, flags) = (*data.get(8)? as u32, *data.get(9)?);
        let (count, start) = (u32_at(data, 12)?, u32_at(data, 16)?);
        let config = data.get(20..)?;
        let size = u32_at(config, 0)?;
        let language = config.get(8..12)?;
        let density = u16_at(config, 14)?;
        let version = if size >= 28 { u16_at(config, 24)? } else { 0 };
        for index in 0..count {
            // Three ways to say where an entry is: 4 bytes each, 2 bytes each, or a list of those there are.
            let (entry, offset) = if flags & 1 != 0 {
                let at = header + index * 4;
                (u16_at(data, at)?, u16_at(data, at + 2)? * 4)
            } else if flags & 2 != 0 {
                match u16_at(data, header + index * 2)? {
                    0xffff => continue,
                    offset => (index, offset * 4),
                }
            } else {
                match u32_at(data, header + index * 4)? {
                    0xffff_ffff => continue,
                    offset => (index, offset),
                }
            };
            let at = start + offset;
            let flags = u16_at(data, at + 2)?;
            let (kind, value) = if flags & 8 != 0 {
                ((flags >> 8) as u8, u32_at(data, at + 4)?)
            } else if flags & 1 != 0 {
                continue;
            } else {
                (*data.get(at + 11)?, u32_at(data, at + 12)?)
            };
            let id = package << 24 | id << 16 | entry as u32;
            values.entry(id).or_default().push(Value {
                language,
                density,
                version,
                kind,
                data: value as u32,
            });
        }
        Some(())
    }

    /// A text in Chinese if there is one, else in the default language.
    pub fn text(&self, id: u32) -> Option<String> {
        self.follow(id, 0, &|values: &[Value]| {
            let rank = |value: &Value| match (&value.language[..2], &value.language[2..]) {
                (b"zh", [0, 0] | b"CN") => 0,
                ([0, 0], _) => 1,
                (b"en", _) => 2,
                (b"zh", _) => 3,
                _ => 4,
            };
            (0..values.len()).min_by_key(|index| rank(&values[*index]))
        })
        .and_then(|(kind, data)| (kind == 3).then(|| self.strings.get(data as usize))?)
    }

    /// The files and colours a drawable stands for: the layered one for new systems first, then pictures, sharpest first.
    fn drawables(&self, id: u32, depth: usize) -> Vec<(u8, u32)> {
        let Some(values) = self.values.get(&id) else {
            return Vec::new();
        };
        let mut order: Vec<&Value> = values
            .iter()
            .filter(|value| value.language[..2] == [0, 0])
            .collect();
        // 0xfffe: any density. Pictures beyond 480 are only bigger, not better, at this size.
        order.sort_by_key(|value| {
            let sharp = match value.density {
                0xfffe => 0,
                480 => 1,
                320 => 2,
                640 => 3,
                density => 1000 - density.min(900),
            };
            (sharp, std::cmp::Reverse(value.version))
        });
        order
            .into_iter()
            .flat_map(|value| match value.kind {
                1 if depth < 6 => self.drawables(value.data, depth + 1),
                kind => vec![(kind, value.data)],
            })
            .collect()
    }

    fn follow(
        &self,
        id: u32,
        depth: usize,
        choose: &dyn Fn(&[Value]) -> Option<usize>,
    ) -> Option<(u8, u32)> {
        let values = self.values.get(&id)?;
        let value = &values[choose(values)?];
        if value.kind == 1 && depth < 6 {
            return self.follow(value.data, depth + 1, choose);
        }
        Some((value.kind, value.data))
    }
}

// ---- Binary XML

#[derive(Default, Debug)]
pub struct Node {
    pub name: String,
    attributes: Vec<Attribute>,
    pub children: Vec<Node>,
}

#[derive(Debug)]
struct Attribute {
    id: u32,
    name: String,
    kind: u8,
    data: u32,
    text: Option<String>,
}

impl Node {
    fn get(&self, id: u32, name: &str) -> Option<&Attribute> {
        self.attributes.iter().find(|attribute| {
            if attribute.id != 0 {
                attribute.id == id
            } else {
                attribute.name == name
            }
        })
    }

    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }
}

pub fn xml(data: &[u8]) -> Option<Node> {
    let (kind, header, whole) = chunk(data, 0)?;
    if kind != 3 {
        return None;
    }
    let mut strings = None;
    let mut ids = Vec::new();
    let mut open = vec![Node::default()];
    let mut at = header;
    while let Some((kind, header, part)) = chunk(whole, at) {
        match kind {
            1 => strings = Pool::new(part),
            0x180 => {
                ids = (header..part.len())
                    .step_by(4)
                    .filter_map(|at| u32_at(part, at))
                    .collect()
            }
            0x102 => {
                let strings = strings.as_ref()?;
                let mut node = Node {
                    name: strings.get(u32_at(part, header + 4)?)?,
                    ..Node::default()
                };
                let start = header + u16_at(part, header + 8)?;
                let size = u16_at(part, header + 10)?;
                for index in 0..u16_at(part, header + 12)? {
                    let at = start + index * size;
                    let name = u32_at(part, at + 4)?;
                    let kind = *part.get(at + 15)?;
                    let data = u32_at(part, at + 16)? as u32;
                    node.attributes.push(Attribute {
                        id: ids.get(name).copied().unwrap_or(0) as u32,
                        name: strings.get(name).unwrap_or_default(),
                        kind,
                        data,
                        text: if kind == 3 {
                            strings.get(data as usize)
                        } else {
                            None
                        },
                    });
                }
                open.push(node);
            }
            0x103 if open.len() > 1 => {
                let done = open.pop()?;
                open.last_mut()?.children.push(done);
            }
            _ => {}
        }
        at += part.len();
    }
    while open.len() > 1 {
        let done = open.pop()?;
        open.last_mut()?.children.push(done);
    }
    open.pop()?.children.into_iter().next()
}

/// From the manifest: the app's label (a text or a resource) and the resources that may be its icon, best first.
pub fn labels(manifest: &Node) -> (Option<String>, Option<u32>, Vec<u32>) {
    let Some(app) = manifest.child("application") else {
        return (None, None, Vec::new());
    };
    let label = app.get(0x0101_0001, "label");
    let icon = [(0x0101_0002, "icon"), (0x0101_052c, "roundIcon")]
        .iter()
        .filter_map(|(id, name)| app.get(*id, name))
        .filter(|icon| icon.kind == 1)
        .map(|icon| icon.data)
        .collect();
    (
        label.and_then(|label| label.text.clone()),
        label
            .filter(|label| label.kind == 1)
            .map(|label| label.data),
        icon,
    )
}

/// The version people see; a few apps keep it in a resource, which is not worth the way.
pub fn version(manifest: &Node) -> Option<String> {
    manifest.get(0x0101_021c, "versionName")?.text.clone()
}

// ---- Icons

/// What an icon still needs from the APK, and the SVG once everything is there.
pub enum Step {
    Need(String),
    Done(String),
    Nothing,
}

const LIMIT: usize = 16;

/// Draws an icon from the files fetched so far. A file it lacks is asked for by name and drawing starts over with it, so
/// this stays a plain function of its input.
pub fn icon(resources: &Resources, id: u32, files: &HashMap<String, Vec<u8>>) -> Step {
    let mut drawing = Drawing {
        resources,
        files,
        need: None,
        defs: String::new(),
        count: 0,
    };
    let picture = drawing.drawable(id, 0);
    if let Some(file) = drawing.need {
        return if files.len() < LIMIT {
            Step::Need(file)
        } else {
            Step::Nothing
        };
    }
    match picture {
        Some(body) => Step::Done(format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 108 108\"><defs>{}</defs>{body}</svg>",
            drawing.defs
        )),
        None => Step::Nothing,
    }
}

struct Drawing<'a> {
    resources: &'a Resources<'a>,
    files: &'a HashMap<String, Vec<u8>>,
    need: Option<String>,
    defs: String,
    count: usize,
}

fn colour(value: u32) -> (String, f32) {
    (
        format!("#{:06x}", value & 0xff_ffff),
        (value >> 24) as f32 / 255.0,
    )
}

fn is_colour(kind: u8) -> bool {
    (0x1c..=0x1f).contains(&kind)
}

fn escape(text: &str) -> String {
    text.chars()
        .filter(|letter| letter.is_ascii_alphanumeric() || " ,.-+\n\t".contains(*letter))
        .collect()
}

pub fn base64(data: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(data.len().div_ceil(3) * 4);
    for group in data.chunks(3) {
        let bits = group
            .iter()
            .chain([0, 0].iter())
            .take(3)
            .fold(0usize, |bits, byte| bits << 8 | *byte as usize);
        for place in 0..4 {
            text.push(if place <= group.len() {
                LETTERS[bits >> (18 - place * 6) & 63] as char
            } else {
                '='
            });
        }
    }
    text
}

impl Drawing<'_> {
    /// An attribute as a number; dimensions count as their plain value.
    fn number(node: &Node, id: u32, name: &str, default: f32) -> f32 {
        let Some(value) = node.get(id, name) else {
            return default;
        };
        match value.kind {
            4 => f32::from_bits(value.data),
            5 => {
                // 24 bits of number with the point in one of four places.
                let shift = [0, 7, 15, 23][(value.data >> 4 & 3) as usize];
                (value.data as i32 >> 8) as f32 / (1u32 << shift) as f32
            }
            6 => {
                (value.data as i32 >> 8) as f32
                    / (1u32 << [0, 7, 15, 23][(value.data >> 4 & 3) as usize]) as f32
            }
            0x10 | 0x11 => value.data as i32 as f32,
            _ => default,
        }
    }

    fn file(&mut self, name: &str) -> Option<&[u8]> {
        match self.files.get(name) {
            Some(data) => Some(data),
            None => {
                self.need.get_or_insert_with(|| name.to_owned());
                None
            }
        }
    }

    /// A drawable as SVG that fills 108 × 108.
    fn drawable(&mut self, id: u32, depth: usize) -> Option<String> {
        if depth > 6 {
            return None;
        }
        for (kind, data) in self.resources.drawables(id, 0) {
            if is_colour(kind) {
                let (fill, opacity) = colour(data);
                return Some(format!("<rect width=\"108\" height=\"108\" fill=\"{fill}\" fill-opacity=\"{opacity}\"/>"));
            }
            if kind != 3 {
                continue;
            }
            let Some(name) = self.resources.strings.get(data as usize) else {
                continue;
            };
            let bytes = self.file(&name)?;
            let kind = match bytes {
                [0x89, b'P', b'N', b'G', ..] => "png",
                [b'R', b'I', b'F', b'F', ..] => "webp",
                [0xff, 0xd8, ..] => "jpeg",
                [3, 0, ..] => {
                    let node = xml(bytes)?;
                    if let Some(body) = self.node(&node, depth) {
                        return Some(body);
                    }
                    if self.need.is_some() {
                        return None;
                    }
                    continue;
                }
                _ => continue,
            };
            let picture = base64(bytes);
            return Some(format!(
                "<image width=\"108\" height=\"108\" href=\"data:image/{kind};base64,{picture}\"/>"
            ));
        }
        None
    }

    /// The drawable an attribute (or the element's only child) names.
    fn named(&mut self, node: &Node, depth: usize) -> Option<String> {
        if let Some(value) = node.get(0x0101_0199, "drawable") {
            if is_colour(value.kind) {
                let (fill, opacity) = colour(value.data);
                return Some(format!("<rect width=\"108\" height=\"108\" fill=\"{fill}\" fill-opacity=\"{opacity}\"/>"));
            }
            if value.kind == 1 {
                if value.data >> 24 == 1 {
                    return system_colour(value.data);
                }
                return self.drawable(value.data, depth + 1);
            }
        }
        node.children
            .first()
            .and_then(|child| self.node(child, depth + 1))
    }

    fn node(&mut self, node: &Node, depth: usize) -> Option<String> {
        if depth > 8 {
            return None;
        }
        match node.name.as_str() {
            "adaptive-icon" => {
                let back = node
                    .child("background")
                    .and_then(|layer| self.named(layer, depth));
                let front = node
                    .child("foreground")
                    .and_then(|layer| self.named(layer, depth));
                if back.is_none() && front.is_none() {
                    return None;
                }
                // Launchers show the middle 72 of 108 with round corners.
                self.count += 1;
                let clip = self.count;
                self.defs += &format!("<clipPath id=\"c{clip}\"><rect x=\"18\" y=\"18\" width=\"72\" height=\"72\" rx=\"18\"/></clipPath>");
                Some(format!(
                    "<g transform=\"matrix(1.5 0 0 1.5 -27 -27)\"><g clip-path=\"url(#c{clip})\">{}{}</g></g>",
                    back.unwrap_or_else(|| "<rect width=\"108\" height=\"108\" fill=\"#fff\"/>".into()),
                    front.unwrap_or_default()
                ))
            }
            "layer-list" => {
                let layers: Vec<String> = node
                    .children
                    .iter()
                    .filter_map(|item| {
                        let body = self.named(item, depth)?;
                        let side = |id, name| Self::number(item, id, name, 0.0);
                        let (left, top) = (side(0x0101_01ad, "left"), side(0x0101_01ae, "top"));
                        let (right, bottom) =
                            (side(0x0101_01af, "right"), side(0x0101_01b0, "bottom"));
                        Some(inset(&body, left, top, right, bottom))
                    })
                    .collect();
                (!layers.is_empty()).then(|| layers.concat())
            }
            "inset" => {
                let body = self.named(node, depth)?;
                let all = node.get(0x0101_04b5, "inset").map(part);
                let side = |id, name| node.get(id, name).map(part).or(all).unwrap_or(0.0);
                Some(inset(
                    &body,
                    side(0x0101_01b7, "insetLeft"),
                    side(0x0101_01b9, "insetTop"),
                    side(0x0101_01b8, "insetRight"),
                    side(0x0101_01ba, "insetBottom"),
                ))
            }
            "bitmap" => {
                let source = node.get(0x0101_0119, "src")?;
                (source.kind == 1).then(|| self.drawable(source.data, depth + 1))?
            }
            "color" => {
                let value = node.get(0x0101_01a5, "color")?;
                self.paint(value).map(|(fill, opacity)| {
                    format!("<rect width=\"108\" height=\"108\" fill=\"{fill}\" fill-opacity=\"{opacity}\"/>")
                })
            }
            "shape" => {
                let gradient = node
                    .child("gradient")
                    .and_then(|gradient| self.gradient(gradient, None));
                let solid = node
                    .child("solid")
                    .and_then(|solid| solid.get(0x0101_01a5, "color"))
                    .and_then(|value| self.paint(value));
                let (fill, opacity) = gradient.map(|fill| (fill, 1.0)).or(solid)?;
                // 1: an oval.
                let round = if Self::number(node, 0x0101_019a, "shape", 0.0) == 1.0 {
                    54
                } else {
                    0
                };
                Some(format!("<rect width=\"108\" height=\"108\" rx=\"{round}\" fill=\"{fill}\" fill-opacity=\"{opacity}\"/>"))
            }
            "vector" => {
                let width = Self::number(node, 0x0101_0402, "viewportWidth", 24.0).max(0.01);
                let height = Self::number(node, 0x0101_0403, "viewportHeight", 24.0).max(0.01);
                let body = self.shapes(node, (width, height));
                // Vectors are stretched to the box like Android does.
                Some(format!(
                    "<g transform=\"scale({} {})\">{body}</g>",
                    108.0 / width,
                    108.0 / height
                ))
            }
            _ => None,
        }
    }

    fn shapes(&mut self, node: &Node, size: (f32, f32)) -> String {
        let mut body = String::new();
        let mut clips = 0;
        for child in &node.children {
            match child.name.as_str() {
                "group" => {
                    let value = |id, name, default| Self::number(child, id, name, default);
                    let (x, y) = (
                        value(0x0101_01b5, "pivotX", 0.0),
                        value(0x0101_01b6, "pivotY", 0.0),
                    );
                    let turn = value(0x0101_0326, "rotation", 0.0);
                    let (wide, high) = (
                        value(0x0101_0324, "scaleX", 1.0),
                        value(0x0101_0325, "scaleY", 1.0),
                    );
                    let (right, down) = (
                        value(0x0101_045a, "translateX", 0.0),
                        value(0x0101_045b, "translateY", 0.0),
                    );
                    body += &format!(
                        "<g transform=\"translate({} {}) rotate({turn}) scale({wide} {high}) translate({} {})\">{}</g>",
                        right + x, down + y, -x, -y, self.shapes(child, size)
                    );
                }
                "clip-path" => {
                    if let Some(path) = child
                        .get(0x0101_0405, "pathData")
                        .and_then(|value| self.string(value))
                    {
                        self.count += 1;
                        clips += 1;
                        self.defs += &format!(
                            "<clipPath id=\"c{}\"><path d=\"{}\"/></clipPath>",
                            self.count,
                            escape(&path)
                        );
                        body += &format!("<g clip-path=\"url(#c{})\">", self.count);
                    }
                }
                "path" => body += &self.path(child, size).unwrap_or_default(),
                _ => {}
            }
        }
        body + &"</g>".repeat(clips)
    }

    fn string(&self, value: &Attribute) -> Option<String> {
        match value.kind {
            3 => value.text.clone(),
            1 => self.resources.text(value.data),
            _ => None,
        }
    }

    fn path(&mut self, node: &Node, size: (f32, f32)) -> Option<String> {
        let path = node
            .get(0x0101_0405, "pathData")
            .and_then(|value| self.string(value))?;
        let mut look = String::new();
        let mut painted = false;
        for (what, id, name, strength, strength_name) in [
            ("fill", 0x0101_0404, "fillColor", 0x0101_04cc, "fillAlpha"),
            (
                "stroke",
                0x0101_0406,
                "strokeColor",
                0x0101_04cb,
                "strokeAlpha",
            ),
        ] {
            let colour = match node.get(id, name) {
                Some(value) => self.paint_in(value, Some(size)),
                None => None,
            };
            if let Some((colour, opacity)) = colour {
                let opacity = opacity * Self::number(node, strength, strength_name, 1.0);
                look += &format!(" {what}=\"{colour}\" {what}-opacity=\"{opacity}\"");
                painted = true;
            } else if what == "fill" {
                look += " fill=\"none\"";
            }
        }
        if !painted {
            return None;
        }
        let width = Self::number(node, 0x0101_0407, "strokeWidth", 0.0);
        let cap = ["butt", "round", "square"]
            [(Self::number(node, 0x0101_040b, "strokeLineCap", 0.0) as usize).min(2)];
        let join = ["miter", "round", "bevel"]
            [(Self::number(node, 0x0101_040c, "strokeLineJoin", 0.0) as usize).min(2)];
        let rule = if Self::number(node, 0x0101_051e, "fillType", 0.0) == 1.0 {
            " fill-rule=\"evenodd\""
        } else {
            ""
        };
        Some(format!(
            "<path d=\"{}\"{look} stroke-width=\"{width}\" stroke-linecap=\"{cap}\" stroke-linejoin=\"{join}\"{rule}/>",
            escape(&path)
        ))
    }

    fn paint(&mut self, value: &Attribute) -> Option<(String, f32)> {
        self.paint_in(value, None)
    }

    /// A colour, or a gradient written as a resource of its own.
    fn paint_in(&mut self, value: &Attribute, size: Option<(f32, f32)>) -> Option<(String, f32)> {
        if is_colour(value.kind) {
            return Some(colour(value.data));
        }
        if value.kind != 1 {
            return None;
        }
        if value.data >> 24 == 1 {
            return system_value(value.data).map(colour);
        }
        for (kind, data) in self.resources.drawables(value.data, 0) {
            if is_colour(kind) {
                return Some(colour(data));
            }
            if kind != 3 {
                continue;
            }
            let name = self.resources.strings.get(data as usize)?;
            let node = xml(self.file(&name)?)?;
            return match node.name.as_str() {
                "gradient" => self.gradient(&node, size).map(|fill| (fill, 1.0)),
                "selector" => {
                    let last = node.children.last()?.get(0x0101_01a5, "color")?;
                    is_colour(last.kind).then(|| colour(last.data))
                }
                _ => None,
            };
        }
        None
    }

    fn gradient(&mut self, node: &Node, size: Option<(f32, f32)>) -> Option<String> {
        let mut stops = Vec::new();
        for (index, item) in node
            .children
            .iter()
            .filter(|child| child.name == "item")
            .enumerate()
        {
            let value = item.get(0x0101_01a5, "color")?;
            let (fill, opacity) = self.plain(value)?;
            stops.push((
                Self::number(item, 0x0101_0514, "offset", index as f32),
                fill,
                opacity,
            ));
        }
        if stops.is_empty() {
            for (at, id, name) in [
                (0.0, 0x0101_019d, "startColor"),
                (0.5, 0x0101_020b, "centerColor"),
                (1.0, 0x0101_019e, "endColor"),
            ] {
                if let Some((fill, opacity)) =
                    node.get(id, name).and_then(|value| self.plain(value))
                {
                    stops.push((at, fill, opacity));
                }
            }
        }
        if stops.is_empty() {
            return None;
        }
        self.count += 1;
        let id = self.count;
        let stops: String = stops
            .iter()
            .map(|(at, fill, opacity)| {
                format!("<stop offset=\"{at}\" stop-color=\"{fill}\" stop-opacity=\"{opacity}\"/>")
            })
            .collect();
        let value = |id, name, default| Self::number(node, id, name, default);
        let kind = value(0x0101_01a1, "type", 0.0);
        self.defs += &match size {
            // A shape's gradient runs across it at an angle, 0 from left to right, 90 upwards.
            None => {
                let angle = value(0x0101_01a0, "angle", 0.0).to_radians();
                let (x, y) = (angle.cos() / 2.0, -angle.sin() / 2.0);
                format!("<linearGradient id=\"g{id}\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">{stops}</linearGradient>", 0.5 - x, 0.5 - y, 0.5 + x, 0.5 + y)
            }
            Some((width, height)) if kind == 1.0 => format!(
                "<radialGradient id=\"g{id}\" gradientUnits=\"userSpaceOnUse\" cx=\"{}\" cy=\"{}\" r=\"{}\">{stops}</radialGradient>",
                value(0x0101_01a2, "centerX", width / 2.0), value(0x0101_01a3, "centerY", height / 2.0),
                value(0x0101_01a4, "gradientRadius", width / 2.0)
            ),
            Some((width, _)) => format!(
                "<linearGradient id=\"g{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">{stops}</linearGradient>",
                value(0x0101_0510, "startX", 0.0), value(0x0101_0511, "startY", 0.0),
                value(0x0101_0512, "endX", width), value(0x0101_0513, "endY", 0.0)
            ),
        };
        Some(format!("url(#g{id})"))
    }

    fn plain(&self, value: &Attribute) -> Option<(String, f32)> {
        if is_colour(value.kind) {
            return Some(colour(value.data));
        }
        if value.kind != 1 {
            return None;
        }
        if value.data >> 24 == 1 {
            return system_value(value.data).map(colour);
        }
        let found = self.resources.drawables(value.data, 0);
        found
            .into_iter()
            .find(|(kind, _)| is_colour(*kind))
            .map(|(_, data)| colour(data))
    }
}

/// The few system colours icons use: black, white, transparent.
fn system_value(id: u32) -> Option<u32> {
    match id {
        0x0106_000c => Some(0xff00_0000),
        0x0106_000b => Some(0xffff_ffff),
        0x0106_000d => Some(0),
        _ => None,
    }
}

fn system_colour(id: u32) -> Option<String> {
    system_value(id).map(|value| {
        let (fill, opacity) = colour(value);
        format!("<rect width=\"108\" height=\"108\" fill=\"{fill}\" fill-opacity=\"{opacity}\"/>")
    })
}

/// An inset, in units of 108: a share of the whole or a dimension.
fn part(value: &Attribute) -> f32 {
    let number = (value.data as i32 >> 8) as f32
        / (1u32 << [0, 7, 15, 23][(value.data >> 4 & 3) as usize]) as f32;
    match value.kind {
        6 => number * 108.0,
        5 => number,
        4 => f32::from_bits(value.data) * 108.0,
        _ => 0.0,
    }
}

fn inset(body: &str, left: f32, top: f32, right: f32, bottom: f32) -> String {
    if [left, top, right, bottom] == [0.0; 4] {
        return body.to_owned();
    }
    let (wide, high) = (
        (108.0 - left - right) / 108.0,
        (108.0 - top - bottom) / 108.0,
    );
    format!("<g transform=\"translate({left} {top}) scale({wide} {high})\">{body}</g>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_pads_the_end() {
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"Man!"), "TWFuIQ==");
    }

    #[test]
    fn damaged_files_are_refused() {
        assert!(xml(b"").is_none());
        assert!(xml(&[3, 0, 8, 0, 255, 255, 255, 255]).is_none());
        assert!(Resources::new(&[2, 0, 12, 0, 12, 0, 0, 0, 1, 0, 0, 0]).is_none());
        for length in 0..64 {
            let mut data = vec![0xffu8; length];
            data.splice(
                0..data.len().min(4),
                [2, 0, 12, 0].into_iter().take(length.min(4)),
            );
            assert!(Resources::new(&data).is_none());
        }
    }

    #[test]
    fn insets_shrink_and_move() {
        assert_eq!(inset("x", 0.0, 0.0, 0.0, 0.0), "x");
        assert!(inset("x", 27.0, 27.0, 27.0, 27.0).contains("translate(27 27) scale(0.5 0.5)"));
    }
}
