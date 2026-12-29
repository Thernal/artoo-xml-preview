# XML preview — Android vectors as pictures inside Artoo

An [Artoo](https://github.com/Thernal/artoo) plugin for Android developers: a vector drawable (`<vector>`) is shown as
the picture it draws, where its XML is read.

![A changed vector in Artoo, before and after](docs/preview.png)

- **In a diff, before and after.** A changed `ic_*.xml` is its two pictures side by side with their sizes in dp; among
  every file in one scroll they are smaller. `M`, or the eye and the code glyph over the file, turns to the XML and back;
  a file you turned to its XML stays so.
- **In Code.** A vector opened there is its picture, large and in its own size beside it, drawn again as the file
  changes on the disk.
- **Your project's colours.** `@color/…` is read from the repository's `res/values` and `res/color`, the file's own
  module first. A colour only the running app knows (`?attr/colorControlNormal`) is drawn in a neutral ink and named.
- **On a ground it is seen on.** A black icon stands on a light ground, a white one on a dark one; the sun and the moon
  pick it for every vector.
- **What is drawn:** paths with fills, strokes and the even-odd rule, groups with their turns and scales, clips, linear
  and radial gradients (`<aapt:attr>`), alpha and tint. A sweep gradient is drawn from its centre outwards, and a path's
  trim is not applied. Of an `<animated-vector>` with its vector inside, the first frame.

It reads files alone: nothing is sent anywhere, and nothing is kept.

## Install

Settings → Plugins → Local → Add… this folder, after `sh scripts/build.sh release`. It needs macOS or Linux and the first
Artoo after 2.4.0: a plugin's page in Code, and the switch from a picture to its XML, came with it.

## Building from source

The plugin is Rust, built against the SDK of an Artoo release (the first line of `artoo-versions.txt`;
`ARTOO_SDK=<folder>` names another): `sh scripts/build.sh`. Against a clone of Artoo:

```sh
ARTOO_PLUGIN_DEV="$PWD/target/aarch64-apple-darwin/debug/libartoo_xml_preview.dylib" path/to/artoo/target/debug/artoo
```

`sh scripts/check.sh` runs rustfmt, clippy with warnings as errors and the tests against the same SDK.

## License

MIT.
