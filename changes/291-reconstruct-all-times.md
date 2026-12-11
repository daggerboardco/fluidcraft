### Fixed

- A parallel solve (two or more ranks) reconstructs every saved time into the case, not only the latest one, so Results, Animate and later inspection see the same time history a serial solve writes (#291).
