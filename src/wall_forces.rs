//! Wall forces (#102, a later feature): the OpenFOAM 14 function-object
//! entries that compute forces and force coefficients on chosen walls, and
//! the reader of what they write. Not wired into the case writer or the app
//! yet; see docs/proposals/wall-forces.md.
//!
//! The entries use OpenFOAM's own configurations
//! (`etc/caseDicts/functions/forces/forcesIncompressible` and
//! `forceCoeffsIncompressible`) through `#includeFunc`, as the case writer
//! already does for `yPlus`.

/// What to sum the forces over, and about which point moments are taken.
#[derive(Clone, Debug, PartialEq)]
pub struct Forces {
    /// The function object's name: its folder under `postProcessing`.
    pub name: String,
    /// The wall patches (boundary condition names).
    pub patches: Vec<String>,
    /// Density in kg/m³: incompressible pressure is kinematic.
    pub density: f64,
    /// Centre of rotation for moments, in metres.
    pub centre: [f64; 3],
    pub pitch_axis: [f64; 3],
}

/// The references coefficients are made with.
#[derive(Clone, Debug, PartialEq)]
pub struct Coefficients {
    /// Free-stream speed in m/s.
    pub speed: f64,
    /// Reference length (moments) in m and area in m².
    pub length: f64,
    pub area: f64,
    pub lift: [f64; 3],
    pub drag: [f64; 3],
}

fn word(name: &str) -> Result<&str, String> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.');
    ok.then_some(name)
        .ok_or_else(|| format!("{name:?} is not a patch or function name OpenFOAM accepts"))
}

fn vector(v: [f64; 3]) -> Result<String, String> {
    if v.iter().all(|x| x.is_finite()) {
        Ok(format!("({} {} {})", v[0], v[1], v[2]))
    } else {
        Err("a vector has a value that is not a finite number".into())
    }
}

fn unit(v: [f64; 3], what: &str) -> Result<String, String> {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if !(length.is_finite() && length > 0.0) {
        return Err(format!("the {what} direction is zero"));
    }
    vector(v.map(|x| x / length))
}

fn positive(value: f64, what: &str) -> Result<f64, String> {
    (value.is_finite() && value > 0.0)
        .then_some(value)
        .ok_or_else(|| format!("the {what} must be a positive number"))
}

impl Forces {
    fn common(&self) -> Result<String, String> {
        if self.patches.is_empty() {
            return Err("choose at least one wall".into());
        }
        let patches: Vec<&str> = self
            .patches
            .iter()
            .map(|p| word(p))
            .collect::<Result<_, _>>()?;
        Ok(format!(
            "name={}, patches=({}), rhoInf={}, CofR={}, pitchAxis={}",
            word(&self.name)?,
            patches.join(" "),
            positive(self.density, "density")?,
            vector(self.centre)?,
            unit(self.pitch_axis, "pitch axis")?,
        ))
    }

    /// The controlDict `functions` line for the forces and moments.
    pub fn entry(&self) -> Result<String, String> {
        Ok(format!(
            "#includeFunc forcesIncompressible({})",
            self.common()?
        ))
    }

    /// The line for the force and moment coefficients.
    pub fn coefficients_entry(&self, c: &Coefficients) -> Result<String, String> {
        Ok(format!(
            "#includeFunc forceCoeffsIncompressible({}, magUInf={}, lRef={}, Aref={}, liftDir={}, dragDir={})",
            self.common()?,
            positive(c.speed, "reference speed")?,
            positive(c.length, "reference length")?,
            positive(c.area, "reference area")?,
            unit(c.lift, "lift")?,
            unit(c.drag, "drag")?,
        ))
    }
}

/// One time's forces and moments, as `forces.dat` writes them: pressure and
/// viscous parts in N and N·m.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub time: f64,
    pub pressure: [f64; 3],
    pub viscous: [f64; 3],
    pub moment_pressure: [f64; 3],
    pub moment_viscous: [f64; 3],
}

impl Sample {
    /// Pressure plus viscous force.
    pub fn total(&self) -> [f64; 3] {
        [0, 1, 2].map(|i| self.pressure[i] + self.viscous[i])
    }
}

/// The rows of OpenFOAM 14's `forces.dat`:
/// `time ((px py pz) (vx vy vz)) ((mpx mpy mpz) (mvx mvy mvz))`; comment
/// lines start with `#`. A row that doesn't read is skipped.
pub fn read(text: &str) -> Vec<Sample> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|line| {
            let numbers: Vec<f64> = line
                .replace(['(', ')'], " ")
                .split_whitespace()
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?;
            if numbers.len() != 13 || !numbers.iter().all(|v| v.is_finite()) {
                return None;
            }
            let v = |i: usize| [numbers[i], numbers[i + 1], numbers[i + 2]];
            Some(Sample {
                time: numbers[0],
                pressure: v(1),
                viscous: v(4),
                moment_pressure: v(7),
                moment_viscous: v(10),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall() -> Forces {
        Forces {
            name: "wallForces".into(),
            patches: vec!["wall".into()],
            density: 998.207,
            centre: [0.0; 3],
            pitch_axis: [0.0, 1.0, 0.0],
        }
    }

    #[test]
    fn the_entry_is_the_one_openfoam_14_ran() {
        // The exact line `foamPostProcess -solver incompressibleFluid -func`
        // accepted on a solved pipe case (docs/proposals/wall-forces.md).
        assert_eq!(
            wall().entry().unwrap(),
            "#includeFunc forcesIncompressible(name=wallForces, patches=(wall), rhoInf=998.207, CofR=(0 0 0), pitchAxis=(0 1 0))"
        );
        let c = Coefficients {
            speed: 20.0,
            length: 0.5,
            area: 2.0,
            lift: [0.0, 0.0, 3.0],
            drag: [1.0, 0.0, 0.0],
        };
        assert_eq!(
            wall().coefficients_entry(&c).unwrap(),
            "#includeFunc forceCoeffsIncompressible(name=wallForces, patches=(wall), rhoInf=998.207, CofR=(0 0 0), pitchAxis=(0 1 0), magUInf=20, lRef=0.5, Aref=2, liftDir=(0 0 1), dragDir=(1 0 0))"
        );
    }

    #[test]
    fn bad_inputs_are_refused_with_a_reason() {
        let mut f = wall();
        f.patches = vec!["wall; system(rm)".into()];
        assert!(f.entry().unwrap_err().contains("not a patch"));
        let mut f = wall();
        f.patches.clear();
        assert_eq!(f.entry().unwrap_err(), "choose at least one wall");
        let mut f = wall();
        f.density = 0.0;
        assert!(f.entry().unwrap_err().contains("density"));
        let mut f = wall();
        f.pitch_axis = [0.0; 3];
        assert!(f.entry().unwrap_err().contains("pitch axis"));
        let mut f = wall();
        f.centre = [f64::NAN, 0.0, 0.0];
        assert!(f.entry().is_err());
    }

    #[test]
    fn forces_dat_from_openfoam_14_is_read() {
        // Written by OpenFOAM 14 for the run above (time 3).
        let text = "# Force\n# CofR        : (0.000000e+00 0.000000e+00 0.000000e+00)\n# Time        forces(pressure viscous)\tmoments(pressure viscous)\n3             \t((-4.071850e-04 2.524325e-08 4.960925e-04) (4.129639e-04 -3.512399e-08 9.171033e-04)) ((-2.968854e-09 4.831679e-05 9.791245e-10) (4.814810e-09 1.753134e-05 -1.383513e-09))\nnot a row\n";
        let rows = read(text);
        assert_eq!(rows.len(), 1);
        let s = &rows[0];
        assert_eq!(s.time, 3.0);
        assert_eq!(s.pressure, [-4.071850e-04, 2.524325e-08, 4.960925e-04]);
        assert_eq!(s.viscous[2], 9.171033e-04);
        assert_eq!(s.moment_viscous[1], 1.753134e-05);
        let total = s.total();
        assert!((total[0] - (4.129639e-04 - 4.071850e-04)).abs() < 1e-15);
    }
}
