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

    def test_saved_boundary_forms(self):
        # The forms the OpenFOAM 14 solver writes for the generator's
        # boundary types (#292), verified against real saved fields.
        u = ('FoamFile { format ascii; class volVectorField; object U; } '
             'dimensions [0 1 -1 0 0 0 0]; internalField uniform (0 0 0); '
             'boundaryField { '
             'in { type flowRateInletVelocity; meanVelocity { type constant; value 0.5; } '
             'profile { type laminarBL; } value uniform (0 0 0); } '
             'out { type pressureInletOutletVelocity; tangentialVelocity uniform (0 0 0); '
             'value uniform (0 0 0); } '
             'side { type slip; } '
             'wall { type noSlip; } }')
        validate_text(u,'U',1,{'in':1,'out':1,'side':1,'wall':1})
        p = ('FoamFile { format ascii; class volScalarField; object p; } '
             'dimensions [0 2 -2 0 0 0 0]; internalField uniform 0; '
             'boundaryField { '
             'out { type totalPressure; rho rho; psi none; gamma 1; p0 uniform 0; value uniform 0; } '
             'side { type zeroGradient; } }')
        validate_text(p,'p',1,{'out':1,'side':1})
        for bad in [
            # A Function1 other than constant is not a generated form.
            u.replace('type constant; value 0.5;','type table; value 0.5;'),
            # Nonfinite or malformed rate values fail closed.
            u.replace('value 0.5;','value 1e999;'),
            u.replace('value 0.5;','value nan;'),
            # An unknown profile name is refused.
            u.replace('type laminarBL;','type myProfile;'),
            # Entries belong to their type only.
            u.replace('side { type slip; }','side { type slip; tangentialVelocity uniform (0 0 0); }'),
            p.replace('gamma 1;','gamma 1; psi rho;'),
            p.replace('p0 uniform 0;','p0 uniform 1e999;'),
            p.replace('psi none;','psi none; garbage 1;'),
            # A duplicated entry is refused.
            u.replace('tangentialVelocity uniform (0 0 0); value','tangentialVelocity uniform (0 0 0); tangentialVelocity uniform (0 0 0); value'),
            # The generator never writes massFlowRate (converted to volumetric).
            u.replace('meanVelocity { type constant; value 0.5; }','massFlowRate { type constant; value 0.5; }'),
        ]:
            with self.subTest(bad=bad[-70:]), self.assertRaises(ValueError):
                validate_text(bad,'U' if bad.startswith('FoamFile { format ascii; class volVectorField') else 'p',1,
                              {'in':1,'out':1,'side':1,'wall':1} if 'slip' in bad else {'out':1,'side':1})
