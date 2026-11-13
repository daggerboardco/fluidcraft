import unittest
from validate_fields import numeric_values, validate_text

class Fields(unittest.TestCase):
    def test_valid_payloads(self):
        for expr,vector,count in [('uniform 0',False,12),('uniform (1 2 3)',True,2),
                                  ('nonuniform List<scalar> 2 (1 -2)',False,2),
                                  ('nonuniform List<vector> 1 ((1 2 3))',True,1)]:
            numeric_values(expr,vector,count)

    def test_bad_payloads(self):
        for expr,vector,count in [('nonuniform List<scalar> 2 (1.2.3)',False,2),
            ('nonuniform List<scalar> 2 (1-2)',False,2),
            ('nonuniform List<scalar> 2 (1e2+3)',False,2),
            ('uniform 1e999',False,1),('uniform nan',False,1),
            ('uniform (1 2)',True,1),('uniform (1 2 1e999)',True,1),
            ('nonuniform List<scalar> 2 (1)',False,2),
            ('nonuniform List<scalar> 1 (1 2)',False,1),
            ('nonuniform List<scalar> 2 (1 garbage 2)',False,2),
            ('nonuniform List<vector> 1 ((1 2 3 4))',True,1),
            ('nonuniform List<scalar> 1 (1e999)',False,1),
            ('nonuniform List<scalar> 1 (1) junk',False,1)]:
            with self.subTest(expr=expr), self.assertRaises(ValueError):
                numeric_values(expr,vector,count)

    def test_complete_field_and_corruption(self):
        good = ('FoamFile { format ascii; class volScalarField; object p; } '
                'dimensions [0 2 -2 0 0 0 0]; internalField nonuniform List<scalar> 2 (1 2); '
                'boundaryField { wall { type fixedValue; value uniform 0; } }')
        validate_text(good,'p',2,{'wall':3})
        for bad in [good.replace('format ascii;', 'garbage format ascii;'),
                    good.replace('format ascii;', 'version 2.0 format ascii;'),
                    good.replace('format ascii;', 'format ascii; format;'),
                    good.replace('object p;', 'object p; garbage'),
                    good.replace('format ascii;', 'format ascii; format binary;'),
                    good.replace('object p;', 'object p; object U;'),
                    good.replace('class volScalarField;', 'class volScalarField; class volVectorField;'),
                    good.replace('value uniform 0;', ''),
                    good.replace('type fixedValue', 'type garbage'),
                    good.replace('nonuniform List<scalar> 2 (1 2)', 'uniform 1/*x*/2'),
                    good.replace('(1 2)','(1e999 2)'),good.replace('(1 2)','(1 garbage)'),
                    good.replace('List<scalar> 2','List<scalar> 3'),
                    good.replace('volScalarField','volVectorField'),
                    good.replace('[0 2 -2','[0 1 -2'),good.replace('object p','object U'),
                    good+'trailing',good.replace('value uniform 0','value uniform 1e999'),
                    good.replace('wall {','other {'),good.replace('internalField','missing')]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                validate_text(bad,'p',2,{'wall':3})
