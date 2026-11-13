"""Strict numeric validation for generated Foundation ASCII U/p/phi fields.

Not a general OpenFOAM reader: unsupported encodings/directives fail closed.
"""
import math
import re
def clean(text):
    return re.sub(r'//[^\n]*|/\*.*?\*/', ' ', text, flags=re.S)


def numeric_values(expression, vector, count):
    token = r'[-+]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][-+]?[0-9]+)?'
    item = r'\(\s*' + token + r'\s+' + token + r'\s+' + token + r'\s*\)' if vector else token
    expression = expression.strip()
    uniform = re.fullmatch(r'uniform\s+(' + item + r')', expression)
    if uniform:
        payload = uniform[1]
    else:
        kind = 'vector' if vector else 'scalar'
        match = re.fullmatch(r'nonuniform\s+List<' + kind + r'>\s+(\d+)\s*\((.*)\)', expression, re.S)
        if not match or int(match[1]) != count:
            raise ValueError('invalid field type or cardinality')
        payload = match[2]
        items = list(re.finditer(item, payload))
        if len(items) != count:
            raise ValueError('invalid number of values')
        cursor = 0
        for value in items:
            gap = payload[cursor:value.start()]
            if gap.strip() or (cursor > 0 and not vector and not gap):
                raise ValueError('invalid field payload')
            cursor = value.end()
        if payload[cursor:].strip():
            raise ValueError('invalid trailing field payload')
    numbers = re.findall(token, payload)
    if any(not math.isfinite(float(n)) for n in numbers):
        raise ValueError('nonfinite numeric field')


def label_list(path):
    text = clean(path.read_text())
    # Mesh label files have one header and one size-prefixed label list.
    body = re.sub(r'^\s*FoamFile\s*\{[^{}]*\}', '', text, count=1)
    match = re.fullmatch(r'\s*(\d+)\s*\(\s*([0-9\s]*)\)\s*', body)
    if not match:
        raise ValueError('unsupported mesh label encoding')
    values = list(map(int, match[2].split()))
    if len(values) != int(match[1]):
        raise ValueError('mesh label count mismatch')
    return values


def validate_saved_field(case, time, field):
    mesh = case/'constant/polyMesh'
    owner = label_list(mesh/'owner')
    neighbour = label_list(mesh/'neighbour')
    if not owner or len(neighbour) > len(owner):
        raise ValueError('invalid mesh counts')
    ncell = max(owner + neighbour) + 1
    patches = {}
    for name, body in re.findall(r'(\w+)\s*\{([^{}]*)\}', clean((mesh/'boundary').read_text())):
        found = re.search(r'\bnFaces\s+(\d+)\s*;', body)
        if found:
            if name in patches:
                raise ValueError('duplicate mesh patch')
            patches[name] = int(found[1])
    if not patches or sum(patches.values()) != len(owner)-len(neighbour):
        raise ValueError('mesh boundary count mismatch')
    validate_text((case/time/field).read_text(), field, len(neighbour) if field == 'phi' else ncell, patches)


def validate_text(text, field, count, patches):
    text = clean(text)
    if '#' in text or '$' in text:
        raise ValueError('field directives unsupported')
    expected = {'U': ('volVectorField', [0, 1, -1, 0, 0, 0, 0]),
                'p': ('volScalarField', [0, 2, -2, 0, 0, 0, 0]),
                'phi': ('surfaceScalarField', [0, 3, -1, 0, 0, 0, 0])}[field]
    header = re.match(r'\s*FoamFile\s*\{([^{}]*)\}', text)
    if not header:
        raise ValueError('missing field header')
    entries = {}
    rest = header[1]
    while rest.strip():
        entry = re.match(r'\s*(version|format|class|object|location|arch)\s+("[^"\n]*"|[^\s;]+)\s*;', rest)
        if not entry or entry[1] in entries:
            raise ValueError('malformed or duplicate header entry')
        entries[entry[1]] = entry[2]
        rest = rest[entry.end():]
    if entries.get('format') != 'ascii' or entries.get('class') != expected[0] or entries.get('object') != field:
        raise ValueError('wrong field encoding, class or object')
    body = text[header.end():]
    dim = re.match(r'\s*dimensions\s*\[([^]\[]+)\]\s*;', body)
    if not dim or list(map(float, dim[1].split())) != expected[1]:
        raise ValueError('wrong field dimensions')
    body = body[dim.end():]
    internal = re.match(r'\s*internalField\s+([^;]+);', body)
    if not internal:
        raise ValueError('missing internal field')
    numeric_values(internal[1], field == 'U', count)
    body = body[internal.end():]
    boundary = re.fullmatch(r'\s*boundaryField\s*\{(.*)\}\s*', body, re.S)
    if not boundary:
        raise ValueError('invalid boundary dictionary')
    remaining = boundary[1]
    seen = set()
    while remaining.strip():
        patch = re.match(r'\s*(\w+)\s*\{([^{}]*)\}', remaining, re.S)
        if not patch or patch[1] not in patches or patch[1] in seen:
            raise ValueError('unsupported or duplicate boundary patch')
        seen.add(patch[1])
        entries = patch[2]
        # Generated fields may contain type and numeric value entries only.
        typ = re.match(r'\s*type\s+(\w+)\s*;', entries)
        if not typ:
            raise ValueError('missing boundary type')
        if typ[1] not in {'fixedValue', 'calculated', 'zeroGradient', 'noSlip', 'empty', 'symmetryPlane'}:
            raise ValueError('unsupported boundary type')
        entries = entries[typ.end():]
        if entries.strip():
            value = re.fullmatch(r'\s*value\s+([^;]+);\s*', entries, re.S)
            if not value:
                raise ValueError('unsupported boundary entries')
            numeric_values(value[1], field == 'U', patches[patch[1]])
        elif patches[patch[1]] and (field == 'phi' or typ[1] in {'fixedValue', 'calculated'}):
            raise ValueError('missing boundary flux values')
        remaining = remaining[patch.end():]
    if seen != set(patches):
        raise ValueError('missing boundary patches')
