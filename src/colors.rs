//! The project's own colours: every `res/values*.xml` colour and `res/color` list of the repository, read off the
//! main thread and kept while they are fresh. Light values: the night ones (`values-night`) are another picture.

use crate::vector::parse_color;
use artoo_plugin_sdk::gpui::App;
use roxmltree::Document;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long what was read is good for.
const FRESH: Duration = Duration::from_secs(20);
/// The most folders walked for them, and how deep: a project, not a disk.
const MOST: usize = 20_000;
const DEEP: usize = 12;
/// How many references are followed to a colour.
const STEPS: usize = 8;

/// A repository's colours: by name, each module's own value.
#[derive(Default, PartialEq, Debug)]
pub struct Colors(HashMap<String, Vec<(PathBuf, String)>>);

struct Kept {
    colors: Arc<Colors>,
    read: Option<Instant>,
    reading: bool,
}

thread_local! {
    static KEPT: RefCell<HashMap<PathBuf, Kept>> = RefCell::default();
    /// The repository each file was last seen in (`lives_in`).
    static LIVES: RefCell<HashMap<String, PathBuf>> = RefCell::default();
}

/// `path` is a file of the repository at `root`.
pub fn lives_in(path: &str, root: &Path) {
    LIVES.with_borrow_mut(|lives| {
        if lives.get(path).map(PathBuf::as_path) != Some(root) {
            lives.insert(path.to_owned(), root.to_owned());
        }
    });
}

/// Where `path` was last seen.
pub fn root_of(path: &str) -> Option<PathBuf> {
    LIVES.with_borrow(|lives| lives.get(path).cloned())
}

/// The colours of the repository at `root` as last read; read again when they are old, the windows drawn anew when
/// that changed them.
pub fn of(root: &Path, cx: &App) -> Arc<Colors> {
    let (colors, read) = KEPT.with_borrow_mut(|kept| {
        let kept = kept.entry(root.to_owned()).or_insert_with(|| Kept {
            colors: Arc::default(),
            read: None,
            reading: false,
        });
        let old = !kept.reading && kept.read.is_none_or(|at| at.elapsed() > FRESH);
        kept.reading |= old;
        (kept.colors.clone(), old)
    });
    if read {
        let root = root.to_owned();
        cx.spawn(async move |cx| {
            let folder = root.clone();
            let now = (cx.background_executor())
                .spawn(async move { Colors::read(&folder) })
                .await;
            let changed = KEPT.with_borrow_mut(|kept| {
                let kept = kept.get_mut(&root)?;
                kept.reading = false;
                kept.read = Some(Instant::now());
                (*kept.colors != now).then(|| kept.colors = Arc::new(now))
            });
            if changed.is_some() {
                cx.update(|cx| cx.refresh_windows());
            }
        })
        .detach();
    }
    colors
}

impl Colors {
    pub fn read(root: &Path) -> Self {
        let mut colors = Self::default();
        let mut left = vec![(root.to_owned(), 0)];
        let mut walked = 0;
        while let Some((dir, depth)) = left.pop() {
            walked += 1;
            if walked > MOST {
                break;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                // Never through a link: it may lead back up.
                if !entry.file_type().is_ok_and(|t| t.is_dir())
                    || name.starts_with('.')
                    || matches!(&*name, "build" | "node_modules" | "Pods" | "target")
                {
                    continue;
                }
                match &*name {
                    "res" => {
                        let module = dir.strip_prefix(root).unwrap_or(&dir).to_owned();
                        colors.read_res(&entry.path(), &module);
                    }
                    _ if depth < DEEP => left.push((entry.path(), depth + 1)),
                    _ => {}
                }
            }
        }
        colors
    }

    fn read_res(&mut self, res: &Path, module: &Path) {
        for text in texts(&res.join("values")) {
            let Ok(doc) = Document::parse(&text.1) else {
                continue;
            };
            for node in (doc.descendants()).filter(|n| n.has_tag_name("color")) {
                if let (Some(name), Some(value)) = (node.attribute("name"), node.text()) {
                    self.add(name, module, value);
                }
            }
        }
        // A list of colours by state: the last, which asks for none, is how it rests.
        for (name, text) in texts(&res.join("color")) {
            let Ok(doc) = Document::parse(&text) else {
                continue;
            };
            let rest = (doc.descendants())
                .filter(|n| n.has_tag_name("item"))
                .filter_map(|n| n.attributes().find(|a| a.name() == "color"))
                .next_back();
            if let Some(color) = rest {
                self.add(&name, module, color.value());
            }
        }
    }

    fn add(&mut self, name: &str, module: &Path, value: &str) {
        (self.0.entry(name.to_owned()).or_default())
            .push((module.to_owned(), value.trim().to_owned()));
    }

    /// The colour `reference` names (`@color/brand`), as the file at `path` sees it: its module's own value before
    /// another's. None for one of the theme's (`?attr/…`) or one not found.
    pub fn resolve(&self, reference: &str, path: &str) -> Option<u32> {
        let mut now = reference.to_owned();
        for _ in 0..STEPS {
            if let Some(color) = parse_color(&now) {
                return Some(color);
            }
            let (kind, name) = now.strip_prefix('@')?.split_once('/')?;
            match kind.trim_start_matches('*') {
                "android:color" => {
                    return match name {
                        "white" => Some(0xffff_ffff),
                        "black" => Some(0xff00_0000),
                        "transparent" => Some(0),
                        _ => None,
                    };
                }
                kind if kind == "color" || kind.ends_with(":color") => {}
                _ => return None,
            }
            let near = |module: &Path| {
                (module.components().zip(Path::new(path).components()))
                    .take_while(|(a, b)| a == b)
                    .count()
            };
            let (_, value) = (self.0.get(name)?.iter()).max_by_key(|(module, _)| near(module))?;
            now = value.clone();
        }
        None
    }
}

/// The XML files of `dir`: each one's name without `.xml`, and its text.
fn texts(dir: &Path) -> Vec<(String, String)> {
    let mut files: Vec<PathBuf> = (std::fs::read_dir(dir).into_iter().flatten().flatten())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "xml"))
        .collect();
    files.sort();
    (files.iter())
        .filter_map(|p| {
            let name = p.file_stem()?.to_string_lossy().into_owned();
            Some((name, std::fs::read_to_string(p).ok()?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_its_modules_own_then_anothers_through_its_names() {
        let root = std::env::temp_dir().join(format!("artoo-xml-preview-{}", std::process::id()));
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "core/src/main/res/values/colors.xml",
            "<resources><color name=\"brand\">#112233</color><color name=\"link\">@color/brand</color></resources>",
        );
        write(
            "login/src/main/res/values/colors.xml",
            "<resources><color name=\"brand\">#445566</color><color name=\"loop\">@color/loop</color></resources>",
        );
        write(
            "core/src/main/res/color/button.xml",
            "<selector xmlns:android=\"http://schemas.android.com/apk/res/android\">\
             <item android:state_enabled=\"false\" android:color=\"#1000\"/><item android:color=\"@color/link\"/></selector>",
        );
        write(
            "core/build/res/values/colors.xml",
            "<resources><color name=\"built\">#fff</color></resources>",
        );
        let colors = Colors::read(&root);
        std::fs::remove_dir_all(&root).ok();
        let (login, core) = (
            "login/src/main/res/drawable/ic.xml",
            "core/src/main/res/drawable/ic.xml",
        );
        assert_eq!(colors.resolve("@color/brand", login), Some(0xff44_5566));
        assert_eq!(colors.resolve("@color/brand", core), Some(0xff11_2233));
        assert_eq!(colors.resolve("@color/button", core), Some(0xff11_2233));
        assert_eq!(
            colors.resolve("@android:color/white", core),
            Some(0xffff_ffff)
        );
        for unknown in [
            "@color/loop",
            "@color/built",
            "?attr/colorPrimary",
            "@color/none",
        ] {
            assert_eq!(colors.resolve(unknown, login), None, "{unknown}");
        }
    }
}
