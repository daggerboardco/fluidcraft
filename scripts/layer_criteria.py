"""Check measure_layers.py output against the wall-layer criteria (#1).

The thresholds are M1-M3 of the verification contract (docs/verification.md,
"Mesh acceptance"), approved by the owner; they are enforced once one measured
run with ADR 0012's layer settings is recorded there. Each wall patch is
checked for:

- covered area: the share of its area with at least one layer;
- full area: the share of its area with every requested layer;
- thickness: the median, over covered faces, of the layer stack's actual
  thickness as a fraction of the requested one (OpenFOAM's thicknessFraction).

Patches that are not walls (inlets, outlets, the far sides of a box) take no
layers and are listed but not checked.
"""
import argparse
import json
import sys
from pathlib import Path

# M1, M2 and M3 in docs/verification.md ("Mesh acceptance").
APPROVED = {'covered_area': 0.95, 'full_area': 0.80, 'thickness_median': 0.75}


def check(measured, walls, thresholds=None):
    """Per patch: ('not checked', None) for non-walls, else (passed, reasons)."""
    limits = dict(APPROVED, **(thresholds or {}))
    out = {}
    for patch, m in sorted(measured.items()):
        if patch not in walls:
            out[patch] = ('not checked', None)
            continue
        reasons = []
        if m['covered_area_fraction'] < limits['covered_area']:
            reasons.append(f"covered area {m['covered_area_fraction']:.1%} < {limits['covered_area']:.0%}")
        if m['full_count_area_fraction'] < limits['full_area']:
            reasons.append(f"full-layer area {m['full_count_area_fraction']:.1%} < {limits['full_area']:.0%}")
        covered = m.get('thickness_fraction_covered')
        median = covered['median'] if covered else 0.0
        if median < limits['thickness_median']:
            reasons.append(f"thickness median {median:.2f} < {limits['thickness_median']:.2f}")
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
    result = check(json.loads(args.measured.read_text()), set(args.walls),
                   {'covered_area': args.covered_area, 'full_area': args.full_area,
                    'thickness_median': args.thickness_median})
    print('Wall-layer criteria M1-M3 (docs/verification.md):', end=' ')
    print(', '.join(f'{k} {v}' for k, v in APPROVED.items()))
    failed = False
    for patch, (verdict, reasons) in result.items():
        print(f'{patch}: {verdict}' + (f" ({'; '.join(reasons)})" if reasons else ''))
        failed |= verdict == 'fail'
    sys.exit(1 if failed else 0)
