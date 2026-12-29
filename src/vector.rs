//! An Android vector drawable read as the SVG that draws the same: its paths, groups, clips and gradients, its tint,
//! its colours as the resolver knows them.

use roxmltree::{Document, Node};
use std::collections::BTreeSet;
use std::fmt::Write as _;

const ANDROID: &str = "http://schemas.android.com/apk/res/android";

/// How far into a file its `<vector` is looked for: past a licence's comment.
const HEAD: usize = 16 * 1024;

/// A vector as an SVG can draw it.
#[derive(Clone, Debug, PartialEq)]
pub struct Vector {
    /// Its size in dp.
    pub size: (f32, f32),
    pub paths: usize,
    /// The colours nobody but the running app knows (`?attr/colorPrimary`), drawn in the neutral ink.
    pub unknown: BTreeSet<String>,
    /// How light its known colours are together, 0 … 1; none with none known.
    pub light: Option<f32>,
    view: (f32, f32),
    body: String,
}

impl Vector {
    /// The SVG, `w` × `h` large.
    pub fn svg(&self, w: f32, h: f32) -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {} {}" preserveAspectRatio="none">{}</svg>"#,
            self.view.0, self.view.1, self.body
        )
    }
}

/// Whether `text` holds a vector drawable, told by its beginning alone.
pub fn is_vector(text: &str) -> bool {
    let end = (0..=HEAD.min(text.len()))
        .rev()
        .find(|&at| text.is_char_boundary(at))
        .unwrap_or(0);
    (text[..end].match_indices("<vector"))
        .any(|(at, tag)| text[at + tag.len()..].starts_with(|c: char| c.is_whitespace()))
}

/// The vector in `text`, its references answered by `color` (`0xAARRGGBB`), those it does not know in `ink`
/// (`0xRRGGBB`).
pub fn read(text: &str, ink: u32, color: &dyn Fn(&str) -> Option<u32>) -> Result<Vector, String> {
    let doc = Document::parse(text.trim_start_matches('\u{feff}').trim_start())
        .map_err(|e| e.to_string())?;
    let root = (doc.descendants())
        .find(|n| n.has_tag_name("vector"))
        .ok_or("no <vector> in it")?;
    let dp = |name| get(root, name).and_then(number).filter(|n| *n > 0.);
    let view = (dp("viewportWidth"), dp("viewportHeight"));
    let size = (dp("width").or(view.0), dp("height").or(view.1));
    let (Some(w), Some(h)) = size else {
        return Err("it says no size".to_owned());
    };
    let mut out = Writer {
        color,
        ink,
        tint: None,
        alpha: get(root, "alpha").and_then(number).unwrap_or(1.),
        body: String::new(),
        ids: 0,
        paths: 0,
        unknown: BTreeSet::new(),
        light: (0., 0.),
    };
    out.tint = get(root, "tint").map(|t| out.color_of(t));
    out.children(root);
    Ok(Vector {
        size: (w, h),
        paths: out.paths,
        unknown: out.unknown,
        light: (out.light.1 > 0.).then(|| out.light.0 / out.light.1),
        view: (view.0.unwrap_or(w), view.1.unwrap_or(h)),
        body: out.body,
    })
}

/// A colour, and whether it is known.
type Color = (u32, bool);

struct Writer<'a> {
    color: &'a dyn Fn(&str) -> Option<u32>,
    ink: u32,
    tint: Option<Color>,
    alpha: f32,
    body: String,
    ids: usize,
    paths: usize,
    unknown: BTreeSet<String>,
    /// The known colours' lightness summed, and how many.
    light: (f32, f32),
}

impl Writer<'_> {
    fn color_of(&mut self, value: &str) -> Color {
        match parse_color(value).or_else(|| (self.color)(value)) {
            Some(color) => (color, true),
            None => {
                self.unknown.insert(value.to_owned());
                (0xff00_0000 | self.ink, false)
            }
        }
    }

    fn id(&mut self, kind: &str) -> String {
        self.ids += 1;
        format!("{kind}{}", self.ids)
    }

    /// `node`'s drawing children, in order; a clip holds for those after it.
    fn children(&mut self, node: Node) {
        let mut clips = 0;
        for child in node.children().filter(Node::is_element) {
            match child.tag_name().name() {
                "path" => self.path(child),
                "group" => {
                    let _ = write!(self.body, r#"<g transform="{}">"#, transform(child));
                    self.children(child);
                    self.body.push_str("</g>");
                }
                "clip-path" => {
                    if let Some(data) = get(child, "pathData") {
                        let (id, data) = (self.id("clip"), escape(data));
                        let _ = write!(
                            self.body,
                            r##"<clipPath id="{id}"><path d="{data}"/></clipPath><g clip-path="url(#{id})">"##
                        );
                        clips += 1;
                    }
                }
                _ => {}
            }
        }
        self.body.push_str(&"</g>".repeat(clips));
    }

    fn path(&mut self, node: Node) {
        let Some(data) = get(node, "pathData") else {
            return;
        };
        self.paths += 1;
        let fill = self.paint(node, "fillColor", "fillAlpha", "fill");
        let stroke = self.paint(node, "strokeColor", "strokeAlpha", "stroke");
        let mut look = format!("{fill}{stroke}");
        if get(node, "fillType") == Some("evenOdd") {
            look.push_str(r#" fill-rule="evenodd""#);
        }
        for (name, to) in [
            ("strokeWidth", "stroke-width"),
            ("strokeMiterLimit", "stroke-miterlimit"),
        ] {
            let said = get(node, name).and_then(number);
            // Android's stroke is 0 wide, and its miter 4, until said.
            let said = said.or((name == "strokeWidth").then_some(0.));
            if let Some(n) = said {
                let _ = write!(look, r#" {to}="{n}""#);
            }
        }
        for (name, to) in [
            ("strokeLineCap", "stroke-linecap"),
            ("strokeLineJoin", "stroke-linejoin"),
        ] {
            if let Some(word) = get(node, name).filter(|w| w.chars().all(char::is_alphabetic)) {
                let _ = write!(look, r#" {to}="{word}""#);
            }
        }
        let _ = write!(self.body, r#"<path d="{}"{look}/>"#, escape(data));
    }

    /// `node`'s fill or stroke: a colour, or a gradient written in place (`<aapt:attr>`).
    fn paint(&mut self, node: Node, name: &str, alpha: &str, to: &str) -> String {
        let alpha = self.alpha * get(node, alpha).and_then(number).unwrap_or(1.);
        let within = (node.children())
            .filter(|n| n.tag_name().name() == "attr")
            .find(|n| (n.attribute("name")).is_some_and(|a| a.rsplit(':').next() == Some(name)))
            .and_then(|n| n.children().find(|n| n.has_tag_name("gradient")));
        if let Some(gradient) = within {
            let id = self.gradient(gradient);
            return format!(r##" {to}="url(#{id})" {to}-opacity="{alpha}""##);
        }
        match get(node, name) {
            Some(color) if color != "@null" => {
                let color = self.color_of(color);
                let (rgb, own) = self.tinted(color);
                format!(r##" {to}="#{rgb:06x}" {to}-opacity="{}""##, own * alpha)
            }
            _ => format!(r#" {to}="none""#),
        }
    }

    /// `color` under the vector's tint, and how opaque: the tint takes its place and keeps its transparency.
    fn tinted(&mut self, (color, known): Color) -> (u32, f32) {
        let opaque = |c: u32| (c >> 24) as f32 / 255.;
        let (rgb, alpha, known) = match self.tint {
            Some((tint, known)) => (tint & 0xff_ffff, opaque(color) * opaque(tint), known),
            None => (color & 0xff_ffff, opaque(color), known),
        };
        if known && alpha > 0.1 {
            self.light.0 += lightness(rgb);
            self.light.1 += 1.;
        }
        (rgb, alpha)
    }

    fn gradient(&mut self, node: Node) -> String {
        let id = self.id("fill");
        let at = |name| get(node, name).and_then(number).unwrap_or(0.);
        let mut stops: Vec<(f32, Color)> = Vec::new();
        for item in node.children().filter(|n| n.has_tag_name("item")) {
            if let Some(color) = get(item, "color") {
                let offset = get(item, "offset").and_then(number).unwrap_or(0.);
                stops.push((offset, self.color_of(color)));
            }
        }
        if stops.is_empty() {
            for (name, offset) in [("startColor", 0.), ("centerColor", 0.5), ("endColor", 1.)] {
                if let Some(color) = get(node, name) {
                    stops.push((offset, self.color_of(color)));
                }
            }
        }
        let spread = match get(node, "tileMode") {
            Some("repeat") => "repeat",
            Some("mirror") => "reflect",
            _ => "pad",
        };
        // SVG has no sweep: its colours go out from its centre instead.
        let radial = matches!(get(node, "type"), Some("radial" | "sweep"));
        let (tag, place) = match radial {
            true => {
                let radius = get(node, "gradientRadius").and_then(number);
                let place = format!(
                    r#"cx="{}" cy="{}" r="{}""#,
                    at("centerX"),
                    at("centerY"),
                    radius.unwrap_or(at("centerX").max(at("centerY")).max(1.))
                );
                ("radialGradient", place)
            }
            false => {
                let place = format!(
                    r#"x1="{}" y1="{}" x2="{}" y2="{}""#,
                    at("startX"),
                    at("startY"),
                    at("endX"),
                    at("endY")
                );
                ("linearGradient", place)
            }
        };
        let _ = write!(
            self.body,
            r#"<{tag} id="{id}" gradientUnits="userSpaceOnUse" spreadMethod="{spread}" {place}>"#
        );
        for (offset, color) in stops {
            let (rgb, alpha) = self.tinted(color);
            let _ = write!(
                self.body,
                r##"<stop offset="{offset}" stop-color="#{rgb:06x}" stop-opacity="{alpha}"/>"##
            );
        }
        let _ = write!(self.body, "</{tag}>");
        id
    }
}

/// `node`'s `android:<name>`.
fn get<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attribute((ANDROID, name)).map(str::trim)
}

/// The number `text` starts with: `24dp`, `0.5`.
fn number(text: &str) -> Option<f32> {
    let end = text
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+')))
        .unwrap_or(text.len());
    text[..end].parse().ok()
}

/// A group's moves, as Android applies them: scaled and turned round its pivot, then moved.
fn transform(node: Node) -> String {
    let at = |name, or| get(node, name).and_then(number).unwrap_or(or);
    let (px, py) = (at("pivotX", 0.), at("pivotY", 0.));
    format!(
        "translate({} {}) rotate({}) scale({} {}) translate({} {})",
        at("translateX", 0.) + px,
        at("translateY", 0.) + py,
        at("rotation", 0.),
        at("scaleX", 1.),
        at("scaleY", 1.),
        -px,
        -py
    )
}

/// `#RGB`, `#ARGB`, `#RRGGBB` or `#AARRGGBB`, as `0xAARRGGBB`.
pub fn parse_color(text: &str) -> Option<u32> {
    let hex = text.trim().strip_prefix('#')?;
    let n = u32::from_str_radix(hex, 16).ok()?;
    let wide = |n: u32, digits: u32| {
        (0..digits).fold(0, |c, i| c | (((n >> (4 * i)) & 0xf) * 0x11) << (8 * i))
    };
    match hex.len() {
        3 => Some(0xff00_0000 | wide(n, 3)),
        4 => Some(wide(n, 4)),
        6 => Some(0xff00_0000 | n),
        8 => Some(n),
        _ => None,
    }
}

fn lightness(rgb: u32) -> f32 {
    let part = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.;
    0.299 * part(16) + 0.587 * part(8) + 0.114 * part(0)
}

fn escape(text: &str) -> String {
    (text.replace('&', "&amp;"))
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEART: &str = include_str!("../fixtures/ic_heart.xml");
    const BADGE: &str = include_str!("../fixtures/ic_badge.xml");

    fn made(text: &str) -> Vector {
        read(text, 0x444746, &|name| {
            (name == "@color/brand").then_some(0xff33_66cc)
        })
        .unwrap()
    }

    #[test]
    fn a_vector_is_told_from_other_xml_by_its_tag() {
        assert!(is_vector(HEART) && is_vector(BADGE));
        for other in [
            "<resources><color name=\"vector\">#fff</color></resources>",
            "<vectors/>",
            "<animated-vector xmlns:android=\"x\"/>",
            "",
        ] {
            assert!(!is_vector(other), "{other}");
        }
        // Cut where a letter of many bytes stands.
        assert!(!is_vector(&"ə".repeat(HEAD)));
    }

    #[test]
    fn a_tint_colours_every_path_and_one_of_the_theme_is_named() {
        let heart = made(HEART);
        assert_eq!((heart.size, heart.paths), ((24., 24.), 1));
        assert!(heart.unknown.contains("?attr/colorControlNormal"));
        assert_eq!(heart.light, None);
        let svg = heart.svg(48., 48.);
        assert!(svg.contains("fill=\"#444746\""), "{svg}");
        assert!(svg.contains("width=\"48\"") && svg.contains("viewBox=\"0 0 24 24\""));
    }

    #[test]
    fn groups_clips_gradients_and_the_projects_colours_are_drawn() {
        let badge = made(BADGE);
        let svg = badge.svg(96., 96.);
        assert!(badge.unknown.is_empty(), "{:?}", badge.unknown);
        assert_eq!(badge.paths, 3);
        for part in [
            "translate(24 24) rotate(45) scale(1 1) translate(-24 -24)",
            "<clipPath id=\"clip1\">",
            "clip-path=\"url(#clip1)\"",
            "<linearGradient id=\"fill2\"",
            "stop-color=\"#ff8800\" stop-opacity=\"0.5",
            "fill=\"#3366cc\"",
            "fill-rule=\"evenodd\"",
            "stroke-linecap=\"round\"",
        ] {
            assert!(svg.contains(part), "{part} in {svg}");
        }
        assert_eq!(svg.matches("<g").count(), svg.matches("</g>").count());
        Document::parse(&svg).unwrap();
    }

    #[test]
    fn the_app_draws_the_picture_and_not_an_empty_one() {
        use artoo_plugin_sdk::gpui::SvgRenderer;
        let app = SvgRenderer::new(std::sync::Arc::new(()));
        for text in [HEART, BADGE] {
            let svg = made(text).svg(48., 48.);
            let drawn = app.render_single_frame(svg.as_bytes(), 1.).unwrap();
            let (pixels, _) = drawn.as_bytes(0).unwrap().as_chunks::<4>();
            let seen = pixels.iter().filter(|p| p[3] > 0x80).count();
            assert!(seen > 1000, "{seen} of {svg}");
        }
    }

    #[test]
    fn colours_are_read_in_each_of_androids_forms() {
        assert_eq!(parse_color("#fff"), Some(0xffff_ffff));
        assert_eq!(parse_color("#8f00"), Some(0x88ff_0000));
        assert_eq!(parse_color("#336699"), Some(0xff33_6699));
        assert_eq!(parse_color("#80336699"), Some(0x8033_6699));
        assert_eq!(parse_color("#12345"), None);
        assert_eq!(parse_color("@color/x"), None);
    }

    #[test]
    fn what_cannot_be_read_says_why() {
        for broken in ["<vector", "<shape/>", "<vector xmlns:android=\"x\"/>"] {
            assert!(read(broken, 0, &|_| None).is_err(), "{broken}");
        }
    }
}
