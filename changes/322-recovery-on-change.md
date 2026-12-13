### Changed

- Recovery snapshots are written when the document actually changed since the last one, debounced by the recovery interval: an idle document is no longer rewritten on the fixed timer, while real changes still reach a snapshot (#308).
