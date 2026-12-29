# XML preview — rules for agents

What the plugin is and what it does: `README.md`. It is one Rust package (`artoo-xml-preview`, a library Artoo loads).

- **Everything written here is English** — code, comments, docs, commits.
- **The SDK is no Cargo dependency.** rustc is given it by flags, as std is: build with `sh scripts/build.sh
  [debug|release] [<artoo-version>] [<target>]` (the version defaults to the first line of `artoo-versions.txt`; the
  SDK is fetched into `.artoo-sdk/`, or `ARTOO_SDK=<folder>` names one). A plain `cargo build`, `cargo test` or
  `cargo clippy` fails without those flags.
- **Before a commit:** `sh scripts/check.sh` passes.
- **Where things are:** `vector.rs` reads a `<vector>` into an SVG, and knows nothing of the app; `colors.rs` finds the
  repository's colours, off the main thread; `draw.rs` lays the pictures out; `file.rs` is the page in Code.
- **Drawn on the main thread:** a vector's picture is made once and kept (`draw::image`); nothing there reads the disk.
- **What the app gives it** is the host's: `review::viewers` (a changed file), `shell::openers` (a file in Code), and the
  switch to the text, which Artoo puts over every text a plugin draws. A piece the host lacks is added there.
- **Never invented:** a colour that is not known is drawn neutral and named, never guessed.
- **Generated, never committed:** `target/`, `.artoo-sdk/`, `dist/`, `Cargo.lock`. Scratch goes to `.misc/`, ignored too.
