//! Grid convergence of one quantity over three meshes (#2, #3): the
//! observed order, the Richardson-extrapolated value and the grid
//! convergence index, by the procedure of Celik et al., "Procedure for
//! Estimation and Reporting of Uncertainty Due to Discretization in CFD
//! Applications", J. Fluids Eng. 130(7), 078001 (2008),
//! doi:10.1115/1.2960953 (its equations 1–5, with the safety factor 1.25).

/// One mesh's result: its representative cell size h (for example
/// (volume / cells)^(1/3)) and the quantity's value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub h: f64,
    pub value: f64,
}

/// What three meshes say about the quantity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Convergence {
    /// Observed order of accuracy p.
    pub order: f64,
    /// The value extrapolated to zero cell size.
    pub extrapolated: f64,
    /// Relative difference between the two finest meshes, |φ1 − φ2| / |φ1|.
    pub fine_difference: f64,
    /// Grid convergence index of the finest mesh: 1.25 e21 / (r21^p − 1).
    pub gci_fine: f64,
    /// True when the three values approach monotonically (not oscillating).
    pub monotonic: bool,
}

/// Grid convergence from three meshes given finest first. `None` when the
/// sizes do not get finer, a difference or the finest value is zero (nothing
/// to estimate), or the observed order does not converge.
pub fn three_meshes(fine: Sample, medium: Sample, coarse: Sample) -> Option<Convergence> {
    let (r21, r32) = (medium.h / fine.h, coarse.h / medium.h);
    if !(r21 > 1.0 && r32 > 1.0) {
        return None;
    }
    let e21 = medium.value - fine.value;
    let e32 = coarse.value - medium.value;
    // A zero difference makes ln|e32/e21| infinite or NaN below, so the
    // iteration returns None for equal values without a check of its own.
    if fine.value == 0.0 {
        return None;
    }
    let ratio = e32 / e21;
    let s = ratio.signum();
    // p from |ln|e32/e21| + q(p)| / ln r21, q(p) = ln((r21^p − s)/(r32^p − s)),
    // solved by fixed-point iteration (Celik eq. 3).
    let mut p: f64 = 2.0;
    let mut converged = false;
    for _ in 0..200 {
        let q = ((r21.powf(p) - s) / (r32.powf(p) - s)).ln();
        let next = ((ratio.abs()).ln() + q).abs() / r21.ln();
        if !next.is_finite() {
            return None;
        }
        if (next - p).abs() < 1e-10 {
            p = next;
            converged = true;
            break;
        }
        p = next;
    }
    if !converged {
        return None;
    }
    let extrapolated = (r21.powf(p) * fine.value - medium.value) / (r21.powf(p) - 1.0);
    let fine_difference = (e21 / fine.value).abs();
    Some(Convergence {
        order: p,
        extrapolated,
        fine_difference,
        gci_fine: 1.25 * fine_difference / (r21.powf(p) - 1.0),
        // ratio is never ±0 or NaN here: those returned None above.
        monotonic: ratio.is_sign_positive(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_order_quantity_gives_order_two_and_its_exact_value() {
        // φ(h) = 1 + 0.5 h²: exactly second order, φ(0) = 1.
        let f = |h: f64| Sample {
            h,
            value: 1.0 + 0.5 * h * h,
        };
        let c = three_meshes(f(0.1), f(0.141_421_356), f(0.2)).unwrap();
        assert!((c.order - 2.0).abs() < 1e-6, "{c:?}");
        assert!((c.extrapolated - 1.0).abs() < 1e-9, "{c:?}");
        assert!(c.monotonic);
        // e21 = 0.5 (0.02 − 0.01) = 0.005, relative to 1.005.
        assert!((c.fine_difference - 0.005 / 1.005).abs() < 1e-9);
        assert!((c.gci_fine - 1.25 * (0.005 / 1.005) / (2.0 - 1.0)).abs() < 1e-6);
    }

    #[test]
    fn celik_et_al_table_1_case_one() {
        // Celik et al. 2008, Table 1, first column: r21 = 1.5, r32 = 1.333,
        // φ1, φ2, φ3 = 6.063, 5.972, 5.863 give p = 1.53, φext21 = 6.1685,
        // e21a = 1.5 %, GCI21fine = 2.17 %.
        let c = three_meshes(
            Sample {
                h: 1.0,
                value: 6.063,
            },
            Sample {
                h: 1.5,
                value: 5.972,
            },
            Sample {
                h: 2.0,
                value: 5.863,
            },
        )
        .unwrap();
        assert!((c.order - 1.53).abs() < 0.01, "{c:?}");
        assert!((c.extrapolated - 6.1685).abs() < 0.001, "{c:?}");
        assert!((c.fine_difference - 0.015).abs() < 0.0005, "{c:?}");
        assert!((c.gci_fine - 0.0217).abs() < 0.0005, "{c:?}");
    }

    #[test]
    fn oscillating_or_degenerate_meshes_are_said_so() {
        let c = three_meshes(
            Sample {
                h: 1.0,
                value: 1.00,
            },
            Sample {
                h: 1.5,
                value: 1.02,
            },
            Sample {
                h: 2.25,
                value: 0.99,
            },
        )
        .unwrap();
        assert!(!c.monotonic);
        let same = Sample { h: 1.0, value: 1.0 };
        assert!(three_meshes(
            same,
            Sample { h: 2.0, value: 1.0 },
            Sample { h: 4.0, value: 1.1 }
        )
        .is_none());
        assert!(
            three_meshes(
                same,
                Sample { h: 0.5, value: 1.1 },
                Sample { h: 4.0, value: 1.2 }
            )
            .is_none(),
            "not finer"
        );
        assert!(
            three_meshes(
                same,
                Sample { h: 2.0, value: 1.1 },
                Sample { h: 1.5, value: 1.2 }
            )
            .is_none(),
            "coarse not coarser than medium"
        );
        assert!(
            three_meshes(
                Sample { h: 1.0, value: 0.0 },
                Sample { h: 2.0, value: 0.1 },
                Sample { h: 4.0, value: 0.3 }
            )
            .is_none(),
            "finest value zero"
        );
        // An oscillating sequence with r32 exactly 1 would give a finite
        // (meaningless) order if the size check let it through.
        assert!(
            three_meshes(
                Sample {
                    h: 1.0,
                    value: 1.00
                },
                Sample {
                    h: 2.0,
                    value: 1.02
                },
                Sample {
                    h: 2.0,
                    value: 0.99
                }
            )
            .is_none(),
            "coarse the same size as medium"
        );
    }
}
