"""The real-tool scripts find the box's patches from the case, whatever they are named.

The patch names come from the app's own code (src/domain.rs, Face::patch), so a rename
there is what these tests exercise; before this test, the scripts looked for 'inlet'
and 'outlet', which a box has not had since #182.
"""
from pathlib import Path
import re
import tempfile
import unittest

from case_patches import flow_patches, layer_patches
from check_cpu_workflow import flow_through
from check_layers14 import check_coverage

ROOT = Path(__file__).resolve().parent.parent


def box_patches():
    """Face::patch's names, in Face::ALL's order (x-min, x-max, y-min, ...)."""
    source = (ROOT/'src/domain.rs').read_text()
    body = re.search(r'pub (?:const )?fn patch\(self\)[^{]*\{(.*?)\n    \}', source, re.S)[1]
    names = re.findall(r'Self::\w+\s*=>\s*"(\w+)"', body)
    assert len(names) == 6, names
    return names


def field(entries):
    return ('FoamFile { version 2.0; format ascii; class volVectorField; object U; }\n'
            'internalField uniform (0 0 0);\nboundaryField\n{\n'
            + ''.join(f'{name} {{ {body} }}\n' for name, body in entries) + '}\n')


def write_case(root, inflow, pressure, sides, surface='washer'):
    """A case as `fluidcraft new` writes it for External flow, with layers on."""
    (root/'0').mkdir(parents=True)
    (root/'system').mkdir()
    (root/'constant/geometry').mkdir(parents=True)
    (root/'constant/geometry'/(surface+'.stl')).write_text('solid surface')
    u = [(inflow, 'type fixedValue; value uniform (0.1 0 0);'),
         (pressure, 'type pressureInletOutletVelocity; value uniform (0 0 0);')]
    u += [(s, 'type slip;') for s in sides] + [(surface, 'type noSlip;')]
    p = [(inflow, 'type zeroGradient;'), (pressure, 'type fixedValue; value uniform 0;')]
    p += [(s, 'type zeroGradient;') for s in sides + [surface]]
    (root/'0/U').write_text(field(u))
    (root/'0/p').write_text(field(p))
    layers = ''.join(f'        {s}\n        {{\n            nSurfaceLayers 5;\n        }}\n'
                     for s in sides + [surface])
    (root/'system/snappyHexMeshDict').write_text(
        'castellatedMeshControls\n{\n    refinementSurfaces { washer { level (2 3); } }\n}\n'
        'addLayersControls\n{\n    relativeSizes true;\n    layers\n    {\n' + layers
        + '    }\n\n    expansionRatio 1.2;\n}\n')


class BoxPatches(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.case = Path(self.tmp.name)/'case'
        x_min, x_max, *self.sides = box_patches()
        self.inflow, self.pressure = x_min, x_max
        write_case(self.case, x_min, x_max, self.sides)

    def tearDown(self):
        self.tmp.cleanup()

    def test_flow_comes_in_through_the_velocity_face_and_leaves_at_the_pressure_face(self):
        self.assertEqual(flow_patches(self.case), ([self.inflow], [self.pressure]))

    def test_layers_are_on_the_patches_the_mesh_dictionary_names(self):
        self.assertEqual(layer_patches(self.case), sorted(self.sides + ['washer']))

    def test_no_layers_when_the_dictionary_names_none(self):
        (self.case/'system/snappyHexMeshDict').write_text('addLayersControls\n{\n    relativeSizes true;\n}\n')
        self.assertEqual(layer_patches(self.case), [])

    def test_the_workflow_measures_flux_on_the_box_patches(self):
        flux = {self.inflow: -2., self.pressure: 1.9, **{s: 0. for s in self.sides}, 'washer': 0.}
        self.assertEqual(flow_through(self.case, flux), {'in': -2., 'out': 1.9})

    def test_the_workflow_refuses_flow_going_the_wrong_way(self):
        flux = {self.inflow: 2., self.pressure: -2.}
        with self.assertRaises(RuntimeError):
            flow_through(self.case, flux)

    def test_layer_coverage_is_checked_on_the_box_patches(self):
        covered = {'covered_face_fraction': .8}
        bare = {'covered_face_fraction': 0}
        measurement = {self.inflow: bare, self.pressure: bare,
                       **{s: covered for s in self.sides}, 'washer': covered}
        check_coverage(self.case, measurement)
        for patch, wrong in [(self.inflow, covered), (self.sides[0], bare), ('washer', bare)]:
            with self.subTest(patch=patch), self.assertRaises(AssertionError):
                check_coverage(self.case, {**measurement, patch: wrong})


if __name__ == '__main__':
    unittest.main()
