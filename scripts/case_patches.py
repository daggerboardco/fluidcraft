"""Which patches of a generated case let flow in, fix the pressure or get wall layers.

Read from the case's own files (0/U, 0/p, system/snappyHexMeshDict), never from patch
names: the External volume's patches were renamed in #182 (xMin ... zMax), and a
script that looked for 'inlet' and 'outlet' failed against every new case.
"""
import re
from measure_layers import clean

# 0/U types with which a face sets the flow coming in (src/internal_flow.rs).
INFLOW_TYPES = frozenset({'fixedValue', 'flowRateInletVelocity'})
# 0/p types with which a face fixes the pressure.
PRESSURE_TYPES = frozenset({'fixedValue', 'totalPressure'})


def _block(text, name):
    """The body of the dictionary `name { ... }`, braces balanced, or None."""
    match = re.search(r'\b' + re.escape(name) + r'\s*\{', text)
    if not match:
        return None
    depth, start = 1, match.end()
    for i in range(start, len(text)):
        depth += {'{': 1, '}': -1}.get(text[i], 0)
        if depth == 0:
            return text[start:i]
    raise ValueError('unbalanced ' + name)


def boundary_entries(text):
    """{patch: body} of a field file's boundaryField."""
    body = _block(clean(text), 'boundaryField')
    if body is None:
        raise ValueError('missing boundaryField')
    return dict(re.findall(r'(\w+)\s*\{([^{}]*)\}', body))


def _type(body):
    found = re.search(r'\btype\s+(\w+)\s*;', body)
    return found[1] if found else None


def _zero_vector(body):
    found = re.search(r'\bvalue\s+uniform\s+\(([^)]*)\)', body)
    return found is not None and all(float(v) == 0 for v in found[1].split())


def flow_patches(case):
    """(patches flow comes in through, patches that fix the pressure), sorted."""
    u = boundary_entries((case/'0/U').read_text())
    p = boundary_entries((case/'0/p').read_text())
    inflow = sorted(name for name, body in u.items() if _type(body) in INFLOW_TYPES
                    and not (_type(body) == 'fixedValue' and _zero_vector(body)))
    pressure = sorted(name for name, body in p.items() if _type(body) in PRESSURE_TYPES)
    return inflow, pressure


def layer_patches(case):
    """The patches snappyHexMeshDict asks wall layers on, sorted ([] when off)."""
    text = clean((case/'system/snappyHexMeshDict').read_text())
    controls = _block(text, 'addLayersControls')
    layers = _block(controls, 'layers') if controls is not None else None
    if layers is None:
        return []
    return sorted(re.findall(r'(\w+)\s*\{', layers))
