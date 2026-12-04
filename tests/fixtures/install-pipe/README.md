# Install test case: coarse pipe

Not an example and not in the catalogue. The install test
(`.github/workflows/install-test.yml`, `scripts/install_solve.py`) meshes and solves
this case with the installed app after Set up solver, to show that a fresh install
solves a real case. It must take minutes on one rank of a hosted runner, so it is the
pipe example's geometry and base run on a much coarser mesh: 2 mm cells instead of
0.5 mm (about 6,600 cells instead of about 250,000), 3 wall layers, one rank, no
variants.

`fluid.step` and `pipe.step` are copies of `examples/pipe`'s files, and the faces,
fluid and boundary conditions are the pipe example's base run; a unit test
(`example::tests`) checks that they still agree. The full pipe example, with its
reference-grade tolerances, is checked before every release on 4 ranks (ADR 0020).

The build itself checks that the run is steady (no quantity changed by more than
0.5 % over the last half flow-through). Its `reference` holds loose ranges, not
reference values:

| Quantity | Range | Why |
|---|---|---|
| `outlet_mean_velocity` | 0.1 m/s ± 5 % | Mass conservation: the outlet cap has the inlet's area, so flow out equals the 0.1 m/s flowing in. |
| `midplane_max_speed` | 0.1 to 0.2 m/s (0.15 ± 33.33 %) | The peak lies between the mean speed (plug flow) and twice it (fully developed laminar flow). |
| `pressure_drop` | 0.01957 m²/s² ± 50 % | Within half of the full example's reference value: the coarse mesh is not reference-grade, but a far-off value means a broken solve. |

Measured locally with OpenFOAM 14 (one rank): 6,632 cells; 0.10186 m/s, 0.1665 m/s and
0.02070 m²/s².

~~~sh
fluidcraft example build tests/fixtures/install-pipe --out <OUT> --ranks 1
~~~
