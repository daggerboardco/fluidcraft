### Fixed

- The video export GUI test no longer races the export worker: it waits for
  the export to report that it started before reading its pictures (#303).
