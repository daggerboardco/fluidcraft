### Added

- Results > Global: the Grid spacing control guards against a pathological spacing. A spacing that would sample more than 1,000,000 lattice points over the model is raised until the count is under 1,000,000 ÷ 1.3, the raised spacing is kept as the current one, and a warning under the control names the requested and the adjusted spacings; it is also said in the status for screen readers. On a roughly cubic model the finest slider setting is raised this way, and the view stays responsive (#346).
