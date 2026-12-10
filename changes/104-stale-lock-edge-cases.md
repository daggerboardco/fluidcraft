### Fixed

- A case lock whose clearing record could not be removed no longer strands the case: a `.clearing` abandoned by this process names no holder and is removed so the next clear proceeds, instead of every acquire waiting a second and failing (#104).
- On file systems without hard links (vfat, exFAT), a failed write of the `.clearing` record leaves no file behind; an empty record would have named no owner and blocked every later clear (#104).
