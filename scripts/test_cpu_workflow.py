"""Tests for the integrated workflow's evidence reader."""
import unittest
from check_cpu_workflow import scalar_boundary, require, completed_at_one_second

class WorkflowEvidence(unittest.TestCase):
    def test_signed_flux(self):
        data = 'inlet { value nonuniform List<scalar> 3 (-1 -2 -3); }'
        self.assertEqual(sum(scalar_boundary(data, 'inlet', 3)), -6)

    def test_uniform_flux(self):
        self.assertEqual(scalar_boundary('wall { value uniform 0; }','wall',4),[0]*4)

    def test_invalid_flux_fails(self):
        for data in ['inlet { value uniform nan; }',
                     'inlet { value nonuniform List<scalar> 2 (1); }',
                     'other { value uniform 0; }']:
            with self.subTest(data=data), self.assertRaises(RuntimeError):
                scalar_boundary(data,'inlet',2)

    def test_gate_is_not_python_assert(self):
        with self.assertRaises(RuntimeError):
            require(False,'missing evidence')

    def test_actual_final_time_format(self):
        self.assertTrue(completed_at_one_second('Time = 1s\n'))
        self.assertTrue(completed_at_one_second('Time = 1\n'))
        self.assertFalse(completed_at_one_second('Time = 0.1s\n'))
        self.assertFalse(completed_at_one_second('Time = 11s\n'))
        self.assertFalse(completed_at_one_second('Time = 1\nTime = 2\n'))
