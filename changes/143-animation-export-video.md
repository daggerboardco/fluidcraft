### Added

- Export video… on the View toolbar while an Animation is shown saves it as a GIF file: every frame read, once each, drawn offscreen exactly as the view draws it with the colour bar and time, at the Animation's frames per second, in the view's size, 720p, 1080p or a square 1080 × 1080. With Loop or Bounce on, the frames are written once in that order and the file repeats cleanly; off writes first to last. A progress bar and Cancel export show while it is written. MP4 is shown but unavailable until an MP4 encoder is chosen (#143).

### Repository

- New dependency for the GUI: `gif` 0.14.2 (MIT OR Apache-2.0, pure Rust), with `color_quant` 1.1.0 (MIT); recorded in `LICENSES/DEPENDENCIES.md` and licensing.md's Video export section before use (#143).
