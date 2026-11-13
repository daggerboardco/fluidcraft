# Reference evidence inventory — issue #12

Access checked **2026-11-13**. Research only: no simulations, imported fixtures,
digitized plots, numerical passes or experimental-validation claims. This proposal
follows [validation](validation.md), [licensing](../licensing.md) and the
[roadmap](../roadmap.md); it does not approve cases or acceptance thresholds.

## Decision in brief

- **Feasible first verification:** independently generated laminar pipe and plane
  Couette cases, followed by a model-matched independent numerical comparison.
- **Best licensed measured-pump lead:** Liu et al.'s space-diffuser pump [4]. Its
  downloadable CC0 workbook contains experimental and calculated columns, but no
  complete geometry or measurement-uncertainty budget was established. Suitable
  for a bounded provenance/geometry request, **not yet a runnable validation case**.
- **Alternative with documented uncertainty:** Oviedo noncavitating measurements
  [5]. A real data-file/record license conflict, incomplete geometry and an
  electrical-versus-hydraulic efficiency mismatch block adoption.
- **No pump candidate currently qualifies all M1 outputs** (head/flow, torque,
  hydraulic efficiency and pressure distribution) with reproducible geometry,
  uncertainty and unambiguous redistribution rights. Keep M1 validation blocked;
  do not relabel a tutorial, numerical comparison or motor-monitoring dataset.

## Evidence and reuse inventory

“Accessible” means the named page/record was retrieved, not that all linked files
were audited. Dataset rights, article rights and geometry rights are separate.
Unknown terms mean **link/cite only; no fixture import**. Source numerical values
are not project acceptance tolerances.

| Reference / type | Available evidence and geometry | Uncertainty / applicability | Exact observed reuse terms and disposition |
|---|---|---|---|
| [1] OpenStax, *University Physics*, §14.7; analytical baseline | Publisher text gives Poiseuille resistance/flow and plate shear relation. Generate a circular pipe and parallel plates ourselves; no borrowed CAD needed. | Exact solutions under steady, incompressible, constant-viscosity, Newtonian, no-slip, fully developed laminar assumptions. Finite inlet/end effects are not part of those solutions. | Current publisher attribution identifies **CC BY-NC-SA 4.0**, not an assumed historical CC BY license. Cite the scientific relations; independently derive equations/generate fixtures. Do not copy text, figures or tables into redistributable assets. |
| [2] Turbulence Modeling Resource (TMR), flat plate SST family; independent numerical reference | Model equations, nested grids and CFL3D/FUN3D results; separate downloaded incompressible convergence file identifies FUN3D, SC/Tetra and GHOST. Simple plate geometry. | Main case is compressible at Mach 0.2: not an exact incompressible oracle. Match precise SST variant, boundary conditions, normalization and wall treatment. Finite-grid/iteration error remains; reference reports discretization estimates, not measurement uncertainty. | Hosting repository LICENSE is **CC0 1.0 Universal** [3]. Suitable numerical-data lead; pin revision and inspect individual file provenance/exceptions before import. Prefer non-proprietary-code reference columns; do not acquire/copy commercial solver assets. |
| [4] Liu et al. (2020), centrifugal pump with space diffuser; measured plus numerical | Publisher paper §4.1 compares experimental head/efficiency with predictions for the 110° diffuser. Dryad-associated Zenodo workbook was fetched and inspected: “Experimental verification” sheet and distinct experimental/calculated head and efficiency labels. Paper includes geometry schematic/parameters, but record contains only a workbook: no complete CAD, blade surfaces or clearances. | No quantitative measurement-uncertainty budget located in inspected article/workbook labels. Experimental apparatus, efficiency denominator and losses need clarification. Paper explicitly notes neglected leakage/mechanical losses. Other diffuser-study sheets must not automatically be treated as measurements. No independent measured torque or spatial pressure map established. | Article: **CC BY 4.0**, author/source credit required. Dataset record: **CC0** (cc-zero). Keep the two grants separate. Candidate for measured head/flow after geometry and uncertainty acquisition, not full M1 qualification. Workbook metadata contains an author-local path: any future redistribution needs metadata sanitization and preserved provenance, not wholesale copying. |
| [5] Pardo Vigil et al., Oviedo pump; measured noncavitating subset of cavitation study | Retrieved record, README, actual data text and paper PDF. File has head/flow coefficients and efficiency at 1500, 1800, 2100 and 2400 rpm. Paper Table 1 gives a seven-blade closed impeller, 300 mm outlet diameter and other dimensions; no complete CAD found in record. | Paper Table 2: expanded 95% uncertainty at nominal flow QN is ±1.5% for flow and ±1.6% for head; not a blanket off-design bound. Paper pp. 11–13 identifies efficiency including drive/frequency-variator electrical losses: **not CFD hydraulic efficiency**. Torque and pressure-distribution evidence missing. Use only noncavitating subset if subsequently approved. | Record says **CC BY 4.0**, but downloaded README says **CC BY-NC-SA**, without version. **Conflicting terms: no import until rights holder resolves in writing.** Associated article record's CC BY 4.0 does not resolve data rights. No data arrays reproduced here. |
| [6] FDA benchmark centrifugal blood pump; independent multi-laboratory measurements | Primary authors' abstract retrieved through Europe PMC. Clear acrylic four-straight-blade pump; PIV in inlet, blade passage, back gap and outlet diffuser; Newtonian sodium-iodide/glycerin/water analogue. Six conditions, blood-equivalent 2.5–7 L/min, 2500/3500 rpm. Geometry download not verified. | Abstract reports mean velocity variability about 10% at most locations and over 30% in exit diffuser; these are **variability summaries**, not universal 95% uncertainty. Pointwise variance, calibration and geometry tolerances needed. This is a biomedical centrifugal pump, not general industrial-pump qualification or hemolysis validation. No torque/efficiency dataset verified. | No asset-specific reuse grant verified. FDA affiliation does not establish public domain for multi-institution data/CAD or publisher text. Authors' cited NCI Hub download endpoint failed DNS resolution; FDA page attempts timed out. Metadata/abstract accessible; dataset access and rights remain blocked. |
| [7] ERCOFTAC centrifugal pump / U3 lead | Chalmers' primary project proposal confirms an existing 2D grid, intended 3D study, available experimental comparisons and MRF/sliding-grid alternatives. Course page describes the project as “no longer available” (not proof that all underlying data disappeared). | Proposal is not the measurements, uncertainty report or complete 3D geometry. **U3 identity/variant has not been authenticated from retrieved primary experimental records**; do not conflate pump, pump-turbine or conical diffuser. | No explicit experimental-data/geometry reuse license established. OpenFOAM's software license does not license third-party experimental data or meshes. Retain as acquisition lead, not selected reference. |
| [8] CIRA centrifugal-pump operational dataset; measured but unsuitable | Record lists eight daily CSVs with vibration, casing/ambient temperature, outlet pressure and barometer; pump nameplate information, no CFD geometry. | No simultaneous measured inlet pressure, flow or torque in listed channels; nominal nameplate flow/head is not a measured curve. Sensor uncertainty not established. Reject as hydraulic validation. | Record: **CC BY 4.0**. Open licensing alone does not make these measurements fit for purpose. Individual CSVs not audited/imported. |

CC BY 4.0 permits sharing/adaptation including commercial use with attribution,
license notice/link and change indication, without implying endorsement or adding
restrictions. CC0 waives covered copyright/database rights to the extent possible,
with fallback license; it does not clear patents, trademarks or third-party rights.
NC-SA restrictions are not silently compatible with project redistribution policy.
Confirm exact asset notices at the revision imported; this inventory grants no
rights and makes no fair-use exception.

## Proposed quantities and sign contract

Scope: fully flooded, isothermal, incompressible single-phase pump, constant
case density rho and dynamic viscosity mu. Record SI units, gravity g, axis,
rotation origin and angular velocity vector Omega. Control volume includes all
modeled wetted pump passages, leakage paths and stationary inlet/outlet sections
at the experimental measurement stations. Boundary normals point **out of fluid**.
Use absolute/inertial velocity U for energy; rotating-frame velocity is
Urel = U - Omega cross r. Match actual versus blood-equivalent flow, never mix them.

- Signed boundary mass flux is m_j = integral rho U dot n dA (kg/s).
  Define m_in = -m_inlet and m_out = m_outlet, positive in normal pumping;
  Q = m_out/rho (m³/s), while reporting inlet Q separately. Internal interfaces
  cancel and are not extra external ports. Include every leakage port.
- For a port with nonzero net flux, mass-flux average
  avg(f)_j = integral f rho U dot n dA / m_j. Inlet numerator and denominator
  both change sign. Report backflow separately; near-zero net flow invalidates
  this average and efficiency. Do not conceal recirculation with absolute weights.
- Static p is physical pressure in Pa; p_t = p + rho |U|²/2.
  Pump total head H = (avg(p_t)_out - avg(p_t)_in)/(rho g)
  + avg(z)_out - avg(z)_in, positive for added energy. Do not replace average
  speed-squared by squared average speed. Preserve station locations and elevation
  datum; reproduce static-tap reductions separately if that is what was measured.
  Convert kinematic pressure p/rho and reconstruct reduced/hydrostatic pressure
  according to the pinned solver's actual convention before comparison.
- Let T_fluid_on_rotor be pressure-plus-viscous torque exerted by fluid on **all
  modeled rotating wetted walls**, about the recorded axis/origin. Fluid input
  power P_rotor = -Omega dot T_fluid_on_rotor, positive for pumping. Alternatively
  integrate rotor-on-fluid traction with the opposite sign, but never mix the two.
  Record omitted hub/shroud/leakage surfaces. This is not bearing, seal or motor power.
- For balanced single-inlet/single-outlet flow, P_h = rho g Q H and modeled
  hydraulic efficiency eta_h = P_h/P_rotor (dimensionless; multiply by 100 for %).
  Multiport cases require net mechanical-energy flux, not a single arbitrary QH.
  Compare measured shaft or electrical efficiency only with a matched denominator
  and documented loss budget. At zero flow/power mark undefined quantities explicitly.
- Pressure distribution: compare static pressure at matching taps/coordinates,
  datum, frame and phase/averaging window. A head curve alone cannot validate it.
  Source coefficient symbols differ: map definitions explicitly rather than assuming
  phi/psi conventions agree between [4] and [5].

## Proposed evidence methodology — no approved numerical thresholds

1. **Analytical verification first.** For pipe radius R and developed length L,
   pressure drop dp = p_in - p_out > 0 gives
   u(r) = dp (R²-r²)/(4 mu L), Q = pi R⁴ dp/(8 mu L),
   wall-shear magnitude dp R/(2L). For plane Couette gap h, bottom stationary,
   upper speed V and zero pressure gradient: u(y)=Vy/h, shear mu V/h.
   Independently derive/evaluate expected profiles and integrals; compare sampled
   L2/L-infinity velocity errors, flow, pressure drop and wall force. Specify
   periodic/developed boundaries or exclude entrance regions consistently.
2. **Conservation.** Report signed m_out-m_in and normalized imbalance using a
   predeclared nonzero reference flow, plus transient storage
   d(integral rho dV)/dt + sum m_j. Audit rotating interfaces independently for
   paired flux consistency. Check momentum/angular-momentum budgets including
   wall forces/torques, pressure, body forces and storage; MRF source terms must
   be treated consistently. Explain power balance and modeled losses, not only residuals.
3. **Iterative and grid sensitivity.** Freeze geometry, physics, boundary conditions
   and sampling definitions before comparing at least three systematically refined
   meshes. Track head, torque, efficiency, pressure samples, near-wall resolution,
   layer coverage, cell quality and conservation. Tighten iterative convergence so
   iteration error does not dominate mesh differences. Estimate observed order and
   GCI/Richardson uncertainty only when refinement/asymptotic assumptions hold;
   otherwise report nonmonotonicity and unresolved sensitivity, not “grid independent.”
   TMR [2] illustrates both estimates and limitations near singular boundaries.
4. **Time/model sensitivity.** Steady MRF has no physical time-step convergence
   claim: assess iteration and frozen rotor clocking sensitivity. A separately
   approved transient rotor–stator case needs multiple time steps, fixed averaging
   intervals after startup, resolved blade-passing phase, and mean/RMS variability
   over sufficient revolutions. Separate mesh, temporal and sampling errors.
5. **Comparison and uncertainty.** Predeclare operating points and quantities;
   preserve independent reference data before tuning. Record measurement calibration,
   repeatability, geometry/property/BC uncertainty, correlations and coverage factors.
   Propagate head/flow/power uncertainty to efficiency with covariance where relevant;
   do not combine unrelated 95% bounds as independent standard deviations. Report
   signed discrepancy and absolute/relative errors with a stated near-zero policy.
   Missing reference uncertainty is an explicit gap, not zero uncertainty.

## Bounded next step and owner decisions

**Recommendation:** approve a small analytical verification fixture task now;
make [4] the first measured-pump acquisition target, with [5] a conditional backup.
Do not launch broad simulation or implementation against incomplete references.

Before a pump fixture: obtain complete licensed geometry (blade surfaces, volute,
diffuser, clearances, inlet/outlet/tap locations), exact operating speed/flow,
fluid properties/temperature, station definitions, measured pointwise uncertainty,
and torque/power provenance. For [4], clarify workbook column provenance and
experimental efficiency; for [5], resolve license conflict and electrical losses.
If those cannot be obtained, return a blocked decision rather than invent CAD,
digitize undocumented curves or silently reduce required M1 outputs.

Owner approval is needed for selected geometry/regime and reference package,
allowed scope of claims, quantities/normalizations, treatment of missing uncertainty,
and **per-quantity conservation, iteration, grid/time and reference-agreement
thresholds with rationale before tuning**. Approve any supplier contact separately.
Independent review and publication authorization remain required. A future evidence
record must pin source/version/file checksums, reuse notices, sanitized transformations,
solver/mesh versions and commands, properties, patch map, expected/observed results
and unresolved limitations. No acceptance criteria are implicitly inherited from
an author's residual target or published percentage discrepancy.

## Sources and access notes

All successful accesses below returned HTTP 200 on the access date; exceptions
are explicit. No third-party dataset files are stored in this change.

1. [OpenStax §14.7](https://openstax.org/books/university-physics-volume-1/pages/14-7-viscosity-and-turbulence),
   with current [publisher attribution](https://openstax.org/books/university-physics-volume-1/pages/1-introduction).
2. [TMR flat-plate case](https://tmbwg.github.io/turbmodels/flatplate.html),
   [SST results and discretization discussion](https://tmbwg.github.io/turbmodels/flatplate_sst.html),
   [actual incompressible data file](https://tmbwg.github.io/turbmodels/FlatPlate_validation/cf_incomp_results_sstv.dat).
   Legacy NASA-domain request had a certificate-hostname error; no TLS bypass used.
3. [TMR repository CC0 license text](https://raw.githubusercontent.com/TMBWG/turbmodels/main/LICENSE).
4. Liu et al., [primary paper, DOI 10.1371/journal.pone.0228051](https://journals.plos.org/plosone/article?id=10.1371/journal.pone.0228051);
   [dataset metadata and CC0 declaration](https://zenodo.org/api/records/4264956)
   (Dryad DOI 10.5061/dryad.g79cnp5kv);
   [workbook inspected in memory](https://zenodo.org/api/records/4264956/files/Raw_data_material.xlsx/content).
5. Pardo Vigil et al., [dataset metadata](https://zenodo.org/api/records/18500146),
   [README with conflicting license](https://zenodo.org/api/records/18500146/files/ReadMe_RawData_HysteresisBasedStudyCavitationPump.txt/content),
   [noncavitating data file](https://zenodo.org/api/records/18500146/files/Noncavitating_CharacteristicCurves.m/content),
   [article metadata](https://zenodo.org/api/records/18422778),
   [primary manuscript, Tables 1–2 and performance discussion](https://zenodo.org/api/records/18422778/files/01_2025_Pardo_etal_manuscript_JFE_preprint_35.pdf/content)
   (article DOI 10.1115/1.4068622). PDF text extracted in memory; data script read, not executed.
6. Hariharan et al. (2018), DOI 10.1007/s13239-018-00378-y,
   [primary abstract via Europe PMC](https://www.ebi.ac.uk/europepmc/webservices/rest/search?query=EXT_ID:30291585&resultType=core&format=json).
   Malinauskas et al. (2017), DOI 10.1097/MAT.0000000000000499,
   [bibliographic record](https://www.ebi.ac.uk/europepmc/webservices/rest/search?query=DOI:10.1097/MAT.0000000000000499&format=json).
   Author-linked [data endpoint](https://nciphub.org/wiki/FDA_CFD): DNS failure here;
   [FDA CFD page](https://www.fda.gov/medical-devices/science-and-research-medical-devices/computational-fluid-dynamics-cfd-medical-devices): timed out.
7. Chalmers [2009 course page](https://www.tfd.chalmers.se/~hani/kurser/OS_CFD_2009/)
   and [primary ERCOFTAC pump proposal](https://www.tfd.chalmers.se/~hani/kurser/OS_CFD_2009/Master_Msc_proposal_ECP.pdf).
   Search discovery is not experimental-data verification. ERCOFTAC KB UFR 3-09
   resolves to an impinging jet, **not this pump**; it is excluded.
8. Martone and Zazzaro, CIRA, [dataset record](https://zenodo.org/api/records/18479728),
   DOI 10.5281/zenodo.18479728; metadata inspected through Zenodo's dataset search response.

Documentation-only checks: source/file inspection and equation/sign review; no
application build, CFD run or numerical acceptance test performed. Independent
review and repository privacy checks are still required before publication.
