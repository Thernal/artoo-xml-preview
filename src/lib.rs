//! XML preview for Artoo: an Android vector drawable (`<vector>`) shown as its picture where its XML is read — a
//! changed one in a diff, before and after side by side, and one opened in Code. Its colours are the project's own
//! (`@color/…`), read from the repository; one only the running app knows (`?attr/…`) is drawn in a neutral ink and
//! named. The XML is a press away, as a Markdown file's source is.
//!
//! It keeps nothing and asks nobody: the file, and the colours beside it, are all it reads.

mod colors;
mod draw;
mod file;
mod vector;

use artoo_plugin_sdk::review::decorations::{Decorating, Decorations, Decorator};
use artoo_plugin_sdk::review::viewers::{self, Viewer};
use artoo_plugin_sdk::shell::openers;
use artoo_plugin_sdk::{self as sdk, Meta, gpui, review::decorations};
use gpui::App;
use std::rc::Rc;

sdk::plugin!(
    Meta {
        id: env!("CARGO_PKG_NAME"),
        name: "XML preview",
        version: env!("CARGO_PKG_VERSION"),
        repository: env!("CARGO_PKG_REPOSITORY"),
        provides: &[],
        requires: &[],
    },
    install
);

fn install(cx: &mut App) {
    draw::add_icons();
    // A viewer is not told the repository, a decorator is: it puts nothing on a file, and notes where each one lives.
    decorations::add(
        cx,
        Decorator {
            id: "xml-preview.root",
            order: 90,
            decorate: Rc::new(|on: &Decorating, _: &App| {
                if let Some(root) = on.root.filter(|_| draw::claims(on.file)) {
                    colors::lives_in(on.file.path(), root);
                }
                Decorations::default()
            }),
        },
    );
    viewers::add(
        cx,
        Viewer {
            id: "xml-preview.vector",
            order: 50,
            claims: Rc::new(draw::claims),
            draw: Rc::new(|on, cx| draw::changed(on.file, on.alone, cx)),
        },
    );
    openers::add(cx, Rc::new(file::Vectors));
}
