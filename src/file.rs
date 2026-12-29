//! A vector opened in Code: its picture under the file's head, read again as the file changes on the disk.

use crate::{draw, vector};
use artoo_plugin_sdk::gpui::{
    AnyView, App, AppContext, Context, IntoElement, Render, SharedString, Window,
};
use artoo_plugin_sdk::shell::openers::Opener;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How often the file is asked whether it changed while its picture is open.
const LOOK: Duration = Duration::from_secs(1);

pub struct Vectors;

impl Opener for Vectors {
    fn id(&self) -> &'static str {
        "xml-preview.vector"
    }

    fn name(&self) -> SharedString {
        "Vector".into()
    }

    fn claims(&self, path: &Path, head: &[u8]) -> bool {
        // A long licence leaves the tag out of the head: the file itself is asked then.
        path.extension().is_some_and(|e| e == "xml")
            && (vector::is_vector(&String::from_utf8_lossy(head))
                || (head.starts_with(b"<!--") || head.starts_with(b"<?xml"))
                    && in_drawable(path)
                    && std::fs::read_to_string(path).is_ok_and(|text| vector::is_vector(&text)))
    }

    fn open(&self, path: &Path, cx: &mut App) -> AnyView {
        let path = path.to_owned();
        cx.new(|cx| Page::new(path, cx)).into()
    }
}

fn in_drawable(path: &Path) -> bool {
    (path.parent().and_then(Path::file_name))
        .is_some_and(|dir| dir.to_string_lossy().starts_with("drawable"))
}

struct Page {
    path: PathBuf,
    /// The repository it is in, and its path there.
    root: Option<PathBuf>,
    within: String,
    text: String,
    changed: Option<SystemTime>,
}

fn stamp(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl Page {
    fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let root = (path.ancestors().skip(1))
            .find(|dir| dir.join(".git").exists())
            .map(Path::to_owned);
        let within = (root.as_ref().and_then(|root| path.strip_prefix(root).ok()))
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                let look = this.update(cx, |page: &mut Page, cx| {
                    let now = stamp(&page.path);
                    if now != page.changed {
                        page.read(now);
                        cx.notify();
                    }
                });
                if look.is_err() {
                    return;
                }
            }
        })
        .detach();
        let mut page = Self {
            changed: None,
            text: String::new(),
            path,
            root,
            within,
        };
        page.read(stamp(&page.path));
        page
    }

    fn read(&mut self, stamp: Option<SystemTime>) {
        self.changed = stamp;
        self.text = std::fs::read_to_string(&self.path).unwrap_or_default();
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        draw::whole(&self.text, &self.within, self.root.as_deref(), cx)
    }
}
