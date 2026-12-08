### Changed

- The 3D mouse reads spacenavd through its socket instead of the libspnav
  library: nothing is loaded or bundled, the AppImage and the Arch package
  no longer carry libspnav, and with spacenavd not running the 3D mouse
  stays a silent no-op (#226).
