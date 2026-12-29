//! A vector drawn: large on a ground it is seen on, and beside it as large as a phone shows it; a changed one before
//! and after, on one ground, with what changed of its size and what could not be known of its colours.

use crate::colors;
use crate::vector::{self, Vector};
use artoo_plugin_sdk::core::git::FileDiff;
use artoo_plugin_sdk::gpui::{
    self, AnyElement, App, ClickEvent, Div, RenderImage, Rgba, SharedString, div, img, prelude::*,
    rgb,
};
use artoo_plugin_sdk::kit::components::{segment_glyph, segments};
use artoo_plugin_sdk::kit::hover::Hover as _;
use artoo_plugin_sdk::kit::{icons, lucide, px, theme, ui_zoom};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

const MOON: &str = concat!(env!("CARGO_PKG_NAME"), "/moon");

/// The grounds a picture stands on, and the ink a colour of the theme gets there: a phone's light and dark surfaces,
/// not the app's own, so a black icon is seen in a dark app.
const LIGHT: (u32, u32) = (0xfafafa, 0x444746);
const DARK: (u32, u32) = (0x1b1b1f, 0xe3e3e3);
/// Known colours darker than this need the light ground, lighter than that the dark one.
const DIM: f32 = 0.35;
const BRIGHT: f32 = 0.8;

/// The pictures kept made; past it they are made again as they are drawn.
const KEPT: usize = 128;

type Read = Result<Vector, SharedString>;

thread_local! {
    /// The ground picked, until the app quits; none picks what shows the vector.
    static GROUND: Cell<Option<bool>> = const { Cell::new(None) };
    static READ: RefCell<HashMap<u64, Arc<Read>>> = RefCell::default();
    static MADE: RefCell<HashMap<u64, Arc<RenderImage>>> = RefCell::default();
}

/// Adds what the kit has no icon for.
pub fn add_icons() {
    icons::add(
        env!("CARGO_PKG_NAME"),
        &[(
            "moon",
            lucide!(r#"<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/>"#),
        )],
    );
}

/// Whether `file`'s either side is a vector drawable.
pub fn claims(file: &FileDiff) -> bool {
    file.path().ends_with(".xml")
        && [&file.old_text, &file.new_text]
            .into_iter()
            .flatten()
            .any(|text| vector::is_vector(text))
}

/// The vector of a file at `path` in the repository at `root`.
struct Source<'a> {
    text: &'a str,
    path: &'a str,
    root: Option<&'a Path>,
}

impl Source<'_> {
    /// Read for a dark ground or a light one, kept while its text and its colours are the same.
    fn read(&self, dark: bool, cx: &App) -> Arc<Read> {
        let colors = self.root.map(|root| colors::of(root, cx));
        let mut hasher = DefaultHasher::new();
        (self.text, self.path, dark).hash(&mut hasher);
        (colors.as_ref().map(|c| Arc::as_ptr(c) as usize)).hash(&mut hasher);
        let key = hasher.finish();
        if let Some(read) = READ.with_borrow(|kept| kept.get(&key).cloned()) {
            return read;
        }
        let ink = if dark { DARK.1 } else { LIGHT.1 };
        let known = |name: &str| colors.as_ref()?.resolve(name, self.path);
        let read = Arc::new(vector::read(self.text, ink, &known).map_err(SharedString::from));
        keep(&READ, key, read.clone());
        read
    }
}

fn keep<T>(kept: &'static std::thread::LocalKey<RefCell<HashMap<u64, T>>>, key: u64, made: T) {
    kept.with_borrow_mut(|kept| {
        if kept.len() >= KEPT {
            kept.clear();
        }
        kept.insert(key, made);
    });
}

/// `vector` as an image `w` × `h` large, made once and at once: nothing blinks as it is scrolled to.
fn image(vector: &Vector, w: f32, h: f32, cx: &App) -> Option<Arc<RenderImage>> {
    let zoom = ui_zoom();
    let svg = vector.svg(w * zoom, h * zoom);
    let mut hasher = DefaultHasher::new();
    svg.hash(&mut hasher);
    let key = hasher.finish();
    if let Some(made) = MADE.with_borrow(|kept| kept.get(&key).cloned()) {
        return Some(made);
    }
    let made = (cx.svg_renderer().render_single_frame(svg.as_bytes(), 1.)).ok()?;
    keep(&MADE, key, made.clone());
    Some(made)
}

/// Whether the vectors read as `reads` go on the dark ground: the one picked, else the one their colours are seen on,
/// else the app's own.
fn dark_for(reads: &[Arc<Read>]) -> bool {
    if let Some(dark) = GROUND.get() {
        return dark;
    }
    let lights: Vec<f32> = (reads.iter())
        .filter_map(|r| r.as_ref().as_ref().ok()?.light)
        .collect();
    if lights.iter().any(|l| *l < DIM) {
        false
    } else if lights.iter().any(|l| *l > BRIGHT) {
        true
    } else {
        !theme::light()
    }
}

/// `w` × `h` as large as fits a `side` square.
fn fit((w, h): (f32, f32), side: f32) -> (f32, f32) {
    let k = side / w.max(h);
    (w * k, h * k)
}

/// `24 × 24 dp`.
fn dp((w, h): (f32, f32)) -> String {
    format!("{w} × {h} dp")
}

/// The vector on its ground, `side` large, `tone` its frame's colour; `actual` puts it in its own size beside.
fn picture(vector: &Vector, dark: bool, side: f32, tone: Rgba, actual: bool, cx: &App) -> Div {
    let ground = rgb(if dark { DARK.0 } else { LIGHT.0 });
    let drawn = |(w, h): (f32, f32)| {
        div()
            .flex_none()
            .w(px(w))
            .h(px(h))
            .children(image(vector, w, h, cx).map(|image| img(image).size_full()))
    };
    let pad = (side / 10.).max(8.);
    div()
        .flex()
        .items_end()
        .gap(px(12.))
        .child(
            div()
                .flex_none()
                .size(px(side + 2. * pad))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .border_1()
                .border_color(tone)
                .bg(ground)
                .child(drawn(fit(vector.size, side))),
        )
        // One as large as the large one says nothing more.
        .when(
            actual && vector.size.0.max(vector.size.1) < side / 2.,
            |s| {
                s.child(
                    div()
                        .flex_none()
                        .p(px(8.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(theme::island_border())
                        .bg(ground)
                        .child(drawn(vector.size)),
                )
            },
        )
}

fn quiet(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .text_color(theme::muted())
        .child(text.into())
}

/// One side: its name, its picture and its size; what is there instead when it is no vector or cannot be read.
fn side(
    name: Option<(&'static str, Rgba)>,
    read: Option<&Read>,
    dark: bool,
    large: f32,
    cx: &App,
) -> Div {
    let tone = name.map_or_else(theme::island_border, |(_, tone)| tone);
    let missing = |text: SharedString| {
        div()
            .size(px(large * 1.2))
            .p(px(12.))
            .flex()
            .items_center()
            .justify_center()
            .text_center()
            .rounded(px(8.))
            .border_1()
            .border_dashed()
            .border_color(theme::island_border())
            .text_size(px(12.))
            .text_color(theme::faint())
            .child(text)
    };
    let (shown, size) = match read {
        Some(Ok(vector)) => (
            picture(vector, dark, large, tone, name.is_none(), cx),
            Some(dp(vector.size)),
        ),
        Some(Err(why)) => (missing(format!("Not drawn: {why}").into()), None),
        None => (missing("Not a vector".into()), None),
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.))
        .children(name.map(|(name, tone)| {
            div()
                .text_size(px(12.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(tone)
                .child(name)
        }))
        .child(shown)
        .children(size.map(quiet))
}

/// Light · Dark, the ground picked for every vector.
fn grounds(dark: bool) -> Div {
    let pick = |dark: bool| {
        move |_: &ClickEvent, _: &mut gpui::Window, cx: &mut App| {
            GROUND.set(Some(dark));
            cx.refresh_windows();
        }
    };
    segments()
        .child(
            segment_glyph("xml-preview-light", "sun", !dark)
                .tip("On a light ground")
                .on_click(pick(false)),
        )
        .child(
            segment_glyph("xml-preview-dark", MOON, dark)
                .tip("On a dark ground")
                .on_click(pick(true)),
        )
}

/// What the picture does not say itself: how many paths, and the colours only the running app knows.
fn facts(reads: &[Arc<Read>]) -> Div {
    let vectors = || reads.iter().filter_map(|r| r.as_ref().as_ref().ok());
    let mut counts: Vec<String> = vectors().map(|v| v.paths.to_string()).collect();
    counts.dedup();
    let paths = match counts.as_slice() {
        [] => String::new(),
        [one] if one == "1" => "1 path".to_owned(),
        _ => format!("{} paths", counts.join(" → ")),
    };
    let mut unknown: Vec<String> = vectors().flat_map(|v| v.unknown.iter().cloned()).collect();
    unknown.sort();
    unknown.dedup();
    let named = (!unknown.is_empty()).then(|| {
        let said = match unknown.as_slice() {
            [one] => format!("{one} drawn in a neutral colour"),
            many => format!("{} colours drawn neutral", many.len()),
        };
        div()
            .id("xml-preview-unknown")
            .min_w_0()
            .truncate()
            .child(said)
            .tip(format!(
                "Known only as the app runs, or not found: {}",
                unknown.join(", ")
            ))
    });
    div()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(12.))
        .text_size(px(12.))
        .text_color(theme::muted())
        .children(named)
        .child(div().flex_none().child(paths))
}

/// The line over the pictures: the ground, then the facts at its end.
fn bar(dark: bool, reads: &[Arc<Read>]) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .px(px(16.))
        .py(px(8.))
        .border_b_1()
        .border_color(theme::island_border())
        .child(grounds(dark))
        .child(facts(reads))
}

/// The file at `path` as Code shows it.
pub fn whole(text: &str, path: &str, root: Option<&Path>, cx: &App) -> AnyElement {
    let source = Source { text, path, root };
    let dark = dark_for(&[source.read(false, cx)]);
    let read = source.read(dark, cx);
    frame(
        bar(dark, std::slice::from_ref(&read)),
        side(None, Some(&read), dark, 256., cx),
    )
}

fn frame(bar: Div, middle: Div) -> AnyElement {
    div()
        .size_full()
        .min_h_0()
        .flex()
        .flex_col()
        .child(bar)
        .child(
            div()
                .id("xml-preview")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p(px(24.))
                .flex()
                .justify_center()
                .child(middle),
        )
        .into_any_element()
}

/// A changed vector: before and after, alone in the pane with its bar, or smaller among every file.
pub fn changed(file: &FileDiff, alone: bool, cx: &App) -> AnyElement {
    let root = colors::root_of(file.path());
    let sides = [
        (&file.old_text, &file.old_path),
        (&file.new_text, &file.new_path),
    ]
    .map(|(text, path)| {
        Some(Source {
            text: text.as_deref()?,
            path: path.as_deref().unwrap_or(file.path()),
            root: root.as_deref(),
        })
    });
    let read = |dark: bool| {
        [&sides[0], &sides[1]].map(|s| {
            (s.as_ref())
                .filter(|s| vector::is_vector(s.text))
                .map(|s| s.read(dark, cx))
        })
    };
    let both = |reads: &[Option<Arc<Read>>; 2]| -> Vec<Arc<Read>> {
        reads.iter().flatten().cloned().collect()
    };
    let dark = dark_for(&both(&read(false)));
    let reads = read(dark);
    let large = if alone { 256. } else { 96. };
    let names = [("Before", theme::removed()), ("After", theme::added())];
    let shown = (0..2)
        .filter(|i| sides[*i].is_some())
        .map(|i| side(Some(names[i]), reads[i].as_deref(), dark, large, cx));
    let pair = div()
        .flex()
        .flex_wrap()
        .justify_center()
        .items_start()
        .gap(px(if alone { 32. } else { 20. }))
        .children(shown);
    let all = both(&reads);
    match alone {
        true => frame(bar(dark, &all), pair),
        // Among every file it stands in the code's rows, whose face is the code's.
        false => div()
            .font_family(theme::ui_font())
            .px(px(16.))
            .py(px(12.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().flex().child(pair))
            .child(facts(&all))
            .into_any_element(),
    }
}
