"""Strict numeric validation for generated Foundation ASCII U/p/phi fields.

Not a general OpenFOAM reader: unsupported encodings/directives fail closed.
The accepted boundary types and entry forms are those the case generator
writes (docs/adr/0010, #182/#186) and the OpenFOAM 14 solver writes back
into saved fields (#292, verified against the Foundation 14 source and real
saved files).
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


# The boundary types the generator writes for U/p/phi, plus the
# solver-written `calculated` phi and the standard `empty`/`symmetryPlane`
# patches. Anything else fails closed (#292).
BOUNDARY_TYPES = frozenset({
    'fixedValue', 'calculated', 'zeroGradient', 'noSlip', 'slip',
    'empty', 'symmetryPlane', 'pressureInletOutletVelocity',
    'totalPressure', 'flowRateInletVelocity',
})
# The developed-profile Function1 types the generator can name.
PROFILE_TYPES = ('laminarBL', 'turbulentBL')
# The rate entries the generator writes (a MassFlowRate is converted to a
# volumetricFlowRate before writing, so massFlowRate never appears).
FLOW_RATE_ENTRIES = ('meanVelocity', 'volumetricFlowRate')


def _finite_scalar(text):
    number = r'[-+]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][-+]?[0-9]+)?'
    if not re.fullmatch(number, text.strip()) or not math.isfinite(float(text)):
        raise ValueError('nonfinite or unsupported scalar entry')


def extract_patch(text):
    """One `name { ... }` patch with brace matching; saved bodies nest."""
    m = re.match(r'\s*(\w+)\s*\{', text)
    if not m:
        return None
    depth = 0
    for i in range(m.end() - 1, len(text)):
        if text[i] == '{':
            depth += 1
        elif text[i] == '}':
            depth -= 1
            if depth == 0:
                return m[1], text[m.end():i], text[i + 1:]
    return None


def validate_patch_entries(body, field, nfaces):
    """One patch body: its type and the entries the solver writes for it.

    Returns True if the patch carries a `value` entry. Every entry must be
    one the type legitimately writes (the OpenFOAM 14 write() grammars);
    unknown, duplicate or nonfinite entries fail closed.
    """
    typ = re.match(r'\s*type\s+(\w+)\s*;', body)
    if not typ:
        raise ValueError('missing boundary type')
    btype = typ[1]
    if btype not in BOUNDARY_TYPES:
        raise ValueError('unsupported boundary type')
    rest = body[typ.end():]
    seen = set()
    has_value = False

    def consume(name, rest, check):
        if name in seen:
            raise ValueError('duplicate boundary entry')
        seen.add(name)
        check()
        return rest

    while rest.strip():
        # The common numeric value entry.
        m = re.match(r'\s*value\s+([^;]+);', rest)
        if m:
            def check(m=m):
                numeric_values(m[1], field == 'U', nfaces)
            rest = consume('value', rest[m.end():], check)
            has_value = True
            continue
        # flowRateInletVelocity writes its rate as a nested constant
        # Function1 and, for a developed profile, the profile itself.
        m = re.match(
            r'\s*(meanVelocity|volumetricFlowRate)\s*\{\s*type\s+constant\s*;'
            r'\s*value\s+([^;]+);\s*\}', rest)
        if m:
            if btype != 'flowRateInletVelocity' or m[1] not in FLOW_RATE_ENTRIES:
                raise ValueError('unsupported boundary entries')
            def check(m=m):
                _finite_scalar(m[2])
            rest = consume(m[1], rest[m.end():], check)
            continue
        m = re.match(r'\s*profile\s*\{\s*type\s+(\w+)\s*;\s*\}', rest)
        if m:
            if btype != 'flowRateInletVelocity' or m[1] not in PROFILE_TYPES:
                raise ValueError('unsupported boundary entries')
            rest = consume('profile', rest[m.end():], lambda: None)
            continue
        # pressureInletOutletVelocity writes the tangential velocity.
        m = re.match(r'\s*tangentialVelocity\s+([^;]+);', rest)
        if m:
            if btype != 'pressureInletOutletVelocity':
                raise ValueError('unsupported boundary entries')
            def check(m=m):
                numeric_values(m[1], True, nfaces)
            rest = consume('tangentialVelocity', rest[m.end():], check)
            continue
        # totalPressure writes its model words and scalars.
        m = re.match(r'\s*(rho|psi)\s+(\w+)\s*;', rest)
        if m:
            if btype != 'totalPressure':
                raise ValueError('unsupported boundary entries')
            rest = consume(m[1], rest[m.end():], lambda: None)
            continue
        m = re.match(r'\s*p0\s+([^;]+);', rest)
        if m:
            if btype != 'totalPressure':
                raise ValueError('unsupported boundary entries')
            def check(m=m):
                numeric_values(m[1], False, nfaces)
            rest = consume('p0', rest[m.end():], check)
            continue
        m = re.match(r'\s*gamma\s+([^;]+);', rest)
        if m:
            if btype != 'totalPressure':
                raise ValueError('unsupported boundary entries')
            def check(m=m):
                _finite_scalar(m[1])
            rest = consume('gamma', rest[m.end():], check)
            continue
        raise ValueError('unsupported boundary entries')
    if not has_value and nfaces and (field == 'phi' or btype in ('fixedValue', 'calculated')):
        raise ValueError('missing boundary flux values')
    return has_value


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
        found = extract_patch(remaining)
        if found is None:
            raise ValueError('unsupported or duplicate boundary patch')
        name, body, remaining = found
        if name not in patches or name in seen:
            raise ValueError('unsupported or duplicate boundary patch')
        seen.add(name)
        validate_patch_entries(body, field, patches[name])
    if seen != set(patches):
        raise ValueError('missing boundary patches')
