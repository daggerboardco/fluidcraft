"""Check measure_layers.py output against the wall-layer criteria (#1).

The thresholds are M1-M3 of the verification contract (docs/verification.md,
"Mesh acceptance"), approved by the owner; they are enforced once one measured
run with ADR 0012's layer settings is recorded there. Each wall patch is
checked for:

- covered area: the share of its area with at least one layer;
- full area: the share of its area with every requested layer;
- thickness: the median, over covered faces, of the layer stack's actual
  thickness as a fraction of the requested one (OpenFOAM's thicknessFraction).

Patches that are not walls (inlets, outlets, the outer faces of an External
volume) take no layers and are listed but not checked. A wall that is named
but missing from the measurement, or a missing or non-finite value, fails.
"""
import argparse
import json
import math
import sys
from pathlib import Path

# M1, M2 and M3 in docs/verification.md ("Mesh acceptance").
APPROVED = {'covered_area': 0.95, 'full_area': 0.80, 'thickness_median': 0.75}


def below(value, limit):
    """True when value misses limit; a missing or non-finite value misses it."""
    number = isinstance(value, (int, float)) and not isinstance(value, bool)
    return not (number and math.isfinite(value) and value >= limit)


def check(measured, walls, thresholds=None):
    """Per patch: ('not checked', None) for non-walls, else (passed, reasons)."""
    limits = dict(APPROVED, **(thresholds or {}))
    out = {}
    for wall in sorted(set(walls) - set(measured)):
        out[wall] = ('fail', ['not in the measurement'])
    for patch, m in sorted(measured.items()):
        if patch not in walls:
            out[patch] = ('not checked', None)
            continue
        reasons = []
        covered = m.get('thickness_fraction_covered')
        for label, value, limit, shown, minimum in (
            ('covered area', m.get('covered_area_fraction'), limits['covered_area'], '{:.1%}', '{:.0%}'),
            ('full-layer area', m.get('full_count_area_fraction'), limits['full_area'], '{:.1%}', '{:.0%}'),
            ('thickness median', covered.get('median') if covered else None,
             limits['thickness_median'], '{:.2f}', '{:.2f}'),
        ):
            if below(value, limit):
                number = isinstance(value, (int, float)) and not isinstance(value, bool)
                reasons.append(f"{label} {shown.format(value) if number else 'missing'} < {minimum.format(limit)}")
        out[patch] = ('pass' if not reasons else 'fail', reasons)
    return out


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('measured', type=Path, help='JSON written by measure_layers.py')
    parser.add_argument('--walls', nargs='+', required=True, help='the wall patch names')
    parser.add_argument('--covered-area', type=float, default=APPROVED['covered_area'])
    parser.add_argument('--full-area', type=float, default=APPROVED['full_area'])
    parser.add_argument('--thickness-median', type=float, default=APPROVED['thickness_median'])
    args = parser.parse_args()
    limits = {'covered_area': args.covered_area, 'full_area': args.full_area,
              'thickness_median': args.thickness_median}
    result = check(json.loads(args.measured.read_text()), set(args.walls), limits)
    print('Wall-layer criteria M1-M3 (docs/verification.md)' if limits == APPROVED
          else 'Wall-layer criteria OTHER than M1-M3 (an experiment, not acceptance)', end=': ')
    print(', '.join(f'{k} {v}' for k, v in limits.items()))
    failed = False
    for patch, (verdict, reasons) in result.items():
        print(f'{patch}: {verdict}' + (f" ({'; '.join(reasons)})" if reasons else ''))
        failed |= verdict == 'fail'
    sys.exit(1 if failed else 0)
