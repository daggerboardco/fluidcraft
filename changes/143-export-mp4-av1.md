### Added

- Export video… saves MP4 files, now the default format: AV1 video in an MP4 file, at exactly the Animation's frames per second, in the same sizes, frame order, progress and Cancel as GIF. The dialog says the file holds AV1 video, which current browsers and video players play but some older phones and computers do not; GIF stays for short loops (#143).

### Repository

- New dependencies for the GUI: `rav1e` 0.8.1 (BSD-2-Clause, AOMedia Patent License 1.0) encodes the AV1 video and `muxide` 0.5.0 (MIT OR Apache-2.0) writes the MP4 file; every crate they add is recorded in `LICENSES/DEPENDENCIES.md`, and the patent licence text and rav1e's notices ship in `LICENSES/`. Building the GUI on x86_64 now needs NASM; CI installs it. `rav1d` 1.1.0 (BSD-2-Clause) decodes exported files in the tests only (#143).
