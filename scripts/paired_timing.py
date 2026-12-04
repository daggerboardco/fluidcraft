"""Paired whole-case timings of a baseline and a candidate solver setup (#17).

Each pair copies the same prepared case twice, runs the baseline command in one
copy and the candidate in the other, in alternating order (ABBA...), and times
the whole command (start-up, transfers and teardown included). After each pair
it compares a result file both runs wrote (for example the last time's p or U)
value by value; a pair whose results differ by more than the tolerance is
reported and the speed-up is not claimed. Nothing is run in parallel: one
command at a time (on a shared machine, wrap the whole script in a lock that
every OpenFOAM run there takes, for example with flock).

    python3 scripts/paired_timing.py --case prepared/ --pairs 5 \
        --baseline 'foamRun -parallel …' --candidate '<accelerated command>' \
        --compare 100/p --tolerance 1e-6 --out timings.json
"""
import argparse
import json
import re
import shutil
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

NUMBER = re.compile(r'[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?')


def numbers(path):
    """Every number in a text file, in order (an ASCII OpenFOAM field)."""
    return [float(x) for x in NUMBER.findall(Path(path).read_text())]


def largest_difference(a, b):
    """Largest |a - b| relative to max(|a|, |b|, 1e-30); inf if the shapes differ."""
    if len(a) != len(b):
        return float('inf')
    return max((abs(x - y) / max(abs(x), abs(y), 1e-30) for x, y in zip(a, b)), default=0.0)


def run(command, case):
    start = time.perf_counter()
    done = subprocess.run(command, shell=True, cwd=case, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return time.perf_counter() - start, done.returncode


def pairs(case, baseline, candidate, count, compare, tolerance):
    results = []
    for i in range(count):
        order = [('baseline', baseline), ('candidate', candidate)]
        if i % 2:
            order.reverse()
        pair = {'order': [name for name, _ in order]}
        with tempfile.TemporaryDirectory() as scratch:
            copies = {}
            for name, command in order:
                copy = Path(scratch) / name
                shutil.copytree(case, copy, symlinks=True)
                copies[name] = copy
                seconds, code = run(command, copy)
                pair[name] = {'seconds': seconds, 'exit': code}
            if all(pair[n]['exit'] == 0 for n in ('baseline', 'candidate')):
                diff = largest_difference(numbers(copies['baseline'] / compare), numbers(copies['candidate'] / compare))
                pair['largest_relative_difference'] = diff
                pair['equivalent'] = diff <= tolerance
            else:
                pair['equivalent'] = False
        results.append(pair)
    return results


def summary(results):
    good = [p for p in results if p['equivalent']]
    if not good:
        return {'pairs': len(results), 'equivalent_pairs': 0, 'speedup': None}
    ratios = [p['baseline']['seconds'] / p['candidate']['seconds'] for p in good]
    return {'pairs': len(results), 'equivalent_pairs': len(good),
            'baseline_median_s': statistics.median(p['baseline']['seconds'] for p in good),
            'candidate_median_s': statistics.median(p['candidate']['seconds'] for p in good),
            'speedup_median': statistics.median(ratios),
            'speedup_min': min(ratios), 'speedup_max': max(ratios),
            'speedup': statistics.median(ratios) if len(good) == len(results) else None}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--case', type=Path, required=True)
    parser.add_argument('--baseline', required=True)
    parser.add_argument('--candidate', required=True)
    parser.add_argument('--pairs', type=int, default=5)
    parser.add_argument('--compare', required=True, help='result file, relative to the case')
    parser.add_argument('--tolerance', type=float, default=1e-6)
    parser.add_argument('--out', type=Path)
    args = parser.parse_args()
    results = pairs(args.case, args.baseline, args.candidate, args.pairs, args.compare, args.tolerance)
    report = {'summary': summary(results), 'pairs': results}
    text = json.dumps(report, indent=2)
    if args.out:
        args.out.write_text(text)
    print(text)
