### Fixed

- The strict field validator (`scripts/validate_fields.py`) accepts the boundary types and saved-entry forms the case generator and the OpenFOAM 14 solver legitimately produce — `slip`, `pressureInletOutletVelocity` with its tangential velocity, `totalPressure` with its model entries, and `flowRateInletVelocity` with its nested rate and profile entries — so the opt-in tool-contract test passes on generated cases again (#292).
