"""Read Foundation 14 ASCII layer boundary fields; descriptive, not acceptance."""
import argparse
from collections import Counter
import json
import math
from pathlib import Path
import re


def clean(text):
    return re.sub(r'//[^\n]*|/\*.*?\*/', '', text, flags=re.S)


def values(text, patch, count):
    match = re.search(r'\b' + re.escape(patch) + r'\s*\{([^{}]*)\}', clean(text))
    if not match:
        raise ValueError('missing patch')
    body = match[1]
    uniform = re.search(r'\bvalue\s+uniform\s+([^;]+);', body)
    if uniform:
        data = [float(uniform[1])] * count
    else:
        found = re.search(r'\bvalue\s+nonuniform\s+List<scalar>\s+(\d+)\s*\((.*?)\)\s*;', body, re.S)
        if not found or int(found[1]) != count:
            raise ValueError('invalid field count')
        data = list(map(float, found[2].split()))
    if len(data) != count or any(not math.isfinite(v) or v < 0 for v in data):
        raise ValueError('invalid boundary values')
    return data


def stats(data):
    if not data:
        return None
    ordered = sorted(data)
    return {'min': min(data), 'p05': ordered[int((len(data)-1)*0.05)],
            'median': ordered[(len(data)-1)//2], 'p95': ordered[int((len(data)-1)*0.95)],
            'max': max(data), 'mean': sum(data)/len(data)}


def measure(case, requested=5):
    mesh = case/'constant/polyMesh'
    boundary = clean((mesh/'boundary').read_text())
    patches = {}
    for name, body in re.findall(r'(\w+)\s*\{([^{}]*)\}', boundary):
        n = re.search(r'\bnFaces\s+(\d+);', body)
        start = re.search(r'\bstartFace\s+(\d+);', body)
        if n and start:
            patches[name] = (int(n[1]), int(start[1]))
    if not patches:
        raise ValueError('no mesh patches')
    points = [tuple(map(float, p.split())) for p in re.findall(r'\(([-+\deE.\s]+)\)', clean((mesh/'points').read_text())) if len(p.split()) == 3]
    faces = []
    for count, indices in re.findall(r'(\d+)\(([^()]*)\)', clean((mesh/'faces').read_text())):
        face = list(map(int, indices.split()))
        if len(face) != int(count) or len(face) < 3:
            raise ValueError('invalid face')
        faces.append(face)
    def area(face):
        pts = [points[i] for i in face]
        vector = [0., 0., 0.]
        for a, b in zip(pts, pts[1:] + pts[:1]):
            vector[0] += a[1]*b[2]-a[2]*b[1]
            vector[1] += a[2]*b[0]-a[0]*b[2]
            vector[2] += a[0]*b[1]-a[1]*b[0]
        return math.sqrt(sum(v*v for v in vector))/2
    fields = {name: (case/'0'/name).read_text() for name in ['nSurfaceLayers', 'thickness', 'thicknessFraction']}
    result = {}
    for patch, (count, start) in patches.items():
        if count == 0:
            raise ValueError('empty patch')
        n, thick, fraction = [values(fields[f], patch, count) for f in fields]
        if any(v != int(v) or v > requested for v in n):
            raise ValueError('unexpected layer count')
        areas = [area(face) for face in faces[start:start+count]]
        if len(areas) != count or not all(math.isfinite(a) and a > 0 for a in areas):
            raise ValueError('invalid areas')
        covered = [i for i, v in enumerate(n) if v > 0]
        full = [i for i, v in enumerate(n) if v == requested]
        result[patch] = {'faces': count, 'layer_count_histogram': dict(Counter(map(int, n))),
            'covered_face_fraction': len(covered)/count, 'full_count_face_fraction': len(full)/count,
            'covered_area_fraction': sum(areas[i] for i in covered)/sum(areas),
            'full_count_area_fraction': sum(areas[i] for i in full)/sum(areas),
            'thickness_m_all': stats(thick), 'thickness_m_covered': stats([thick[i] for i in covered]),
            'thickness_fraction_all': stats(fraction), 'thickness_fraction_covered': stats([fraction[i] for i in covered])}
    return result


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('case', type=Path)
    parser.add_argument('--layers', type=int, default=3,
                        help='layers requested (default 3, ADR 0012; the washer experiment used 5)')
    args = parser.parse_args()
    print(json.dumps(measure(args.case, args.layers), indent=2, allow_nan=False))
