"""Generate the Default library's fluid tables (docs/materials/default-fluids.md).

Generation-only dependency: CoolProp==7.2.0, in an isolated environment. The app
reads only the committed SI tables in data/fluids/ and their index,
data/fluids/library.json; it never runs CoolProp.

Each table holds density and dynamic viscosity against temperature at
101 325 Pa. Every sample is evaluated directly, end points included, and the
table is rejected unless linear interpolation at every interval's midpoint is
within MAX_MIDPOINT_ERROR of CoolProp's own value there.

Ranges (docs/materials/default-fluids.md, "How the ranges were chosen"):
single_phase_min_k/max_k are the phase changes at 1 atm (freezing or melting,
boiling or condensation) or, where none applies, the limit of CoolProp's
model; the samples stay inside CoolProp's limits and about 5 K away from a
phase change: at least 5 K, except that water and its solutions end at 95 °C,
4.97 K below water's boiling point, as the water table always has.

Sources: each table lists, per property (density, dynamic viscosity), the
primary literature behind CoolProp's model, generated rather than typed:
for HEOS fluids the BibTeX keys CoolProp gives for the equation of state
(density) and the viscosity model, and for a mixture also its binary-pair
parameters; for INCOMP fluids the reference in CoolProp's own incompressible
data, which is built into its extension module. The keys are resolved in the
BibTeX library CoolProp ships (CoolPropBibTeXLibrary.bib). The one exception
is liquid sodium, whose CoolProp data has no reference: see SODIUM.
"""
import json
import math
import re
import sys
from dataclasses import dataclass
from pathlib import Path

try:
    import CoolProp
    from CoolProp.CoolProp import PropsSI
except ImportError:  # The entry list is tested without CoolProp.
    CoolProp = None

VERSION = '7.2.0'
PRESSURE_PA = 101325.0
# The largest allowed relative difference between linear interpolation at an
# interval's midpoint and CoolProp's value there, for density and viscosity.
MAX_MIDPOINT_ERROR = 0.005
# Automatic steps aim lower, a fifth of the bound, because the largest error
# in an interval can lie a little off its midpoint.
WORKING_ERROR = MAX_MIDPOINT_ERROR / 5
# The steps tried, largest first (K).
STEPS = (20, 10, 5, 2, 1)
ROOT = Path(__file__).resolve().parents[1] / 'data' / 'fluids'
REDISTRIBUTION = 'Generated using MIT-licensed CoolProp; see LICENSES/CoolProp.txt'
# Water's 1-atm boiling point (CoolProp HEOS::Water saturation, 373.124 K),
# rounded down. Solutions of less volatile solutes (salt, glycols, glycerol)
# boil above it, so it is a safe upper phase limit for them.
WATER_BOILING_K = 373.12


def celsius(value):
    """Kelvin for a Celsius temperature, without floating-point noise."""
    return round(value + 273.15, 6)


@dataclass(frozen=True)
class Entry:
    id: str
    name: str
    group: str
    fluid: str
    composition: str
    phase: str
    first_k: float
    last_k: float
    single_phase_min_k: float
    single_phase_max_k: float
    # How the single-phase bounds were set, with a reference where needed.
    bounds: str
    # A fixed step (K), or None to choose steps automatically.
    step_k: float | None = None


# The three tables made before the Default library keep their samples and
# bounds. Their bounds text named the sodium reference in all three; only
# liquid sodium's bounds come from it.
HISTORICAL = 'conservative single-phase envelope'
SODIUM_BOUNDS = (HISTORICAL + '; sodium phase bounds: '
                 'https://webbook.nist.gov/cgi/cbook.cgi?ID=C7440235&Units=SI&Mask=4')
GAS = 'gas from the 1-atm dew point (CoolProp) up to the limit of CoolProp\'s model'
LIQUID = 'liquid between the triple point and the 1-atm boiling point (CoolProp)'
SOLUTION = ('liquid from the freezing point (CoolProp T_freeze) to water\'s 1-atm '
            'boiling point, below the solution\'s own')

ENTRIES = [
    Entry('dry_air', 'Dry air', 'Gas', 'HEOS::Air',
          'CoolProp dry-air mixture; fixed-reference-density approximation', 'gas',
          253.15, 373.15, 250.0, 380.0, HISTORICAL, step_k=1),
    Entry('nitrogen', 'Nitrogen', 'Gas', 'HEOS::Nitrogen', 'N2', 'gas',
          celsius(-190), celsius(1000), 77.36, 2000.0, GAS),
    Entry('oxygen', 'Oxygen', 'Gas', 'HEOS::Oxygen', 'O2', 'gas',
          celsius(-177), celsius(1000), 90.19, 2000.0, GAS),
    Entry('carbon_dioxide', 'Carbon dioxide (gas)', 'Gas', 'HEOS::CarbonDioxide', 'CO2', 'gas',
          celsius(-55), celsius(1000), 216.59, 2000.0,
          'gas from the lower limit of CoolProp\'s model (the triple point, 216.59 K; '
          'at 1 atm CO2 sublimes lower, at 194.7 K) up to its upper limit'),
    # CoolProp's helium viscosity jumps by 2 % at 100 K, where its correlation
    # changes; linear interpolation cannot follow the jump, so the table starts
    # above it.
    Entry('helium', 'Helium', 'Gas', 'HEOS::Helium', 'He', 'gas',
          celsius(-170), celsius(1000), 4.23, 2000.0, GAS),
    Entry('hydrogen', 'Hydrogen', 'Gas', 'HEOS::Hydrogen', 'H2 (normal hydrogen)', 'gas',
          celsius(-247), celsius(700), 20.37, 1000.0, GAS),
    Entry('argon', 'Argon', 'Gas', 'HEOS::Argon', 'Ar', 'gas',
          celsius(-180), celsius(1000), 87.31, 2000.0, GAS),
    Entry('methane', 'Methane', 'Gas', 'HEOS::Methane', 'CH4', 'gas',
          celsius(-156), celsius(350), 111.67, 625.0, GAS),
    Entry('steam', 'Steam (superheated)', 'Gas', 'HEOS::Water', 'H2O vapour', 'gas',
          celsius(105), celsius(700), 373.13, 2000.0, GAS),
    Entry('propane', 'Propane (gas)', 'Gas', 'HEOS::n-Propane', 'C3H8', 'gas',
          celsius(-37), celsius(350), 231.04, 650.0, GAS),
    Entry('ammonia', 'Ammonia (gas)', 'Gas', 'HEOS::Ammonia', 'NH3', 'gas',
          celsius(-28), celsius(400), 239.84, 725.0, GAS),
    Entry('natural_gas', 'Natural gas (typical)', 'Gas', 'HEOS::TypicalNaturalGas.mix',
          'CoolProp typical natural gas: mole fractions methane 0.95123, CO2 0.02555, '
          'ethane 0.01835, propane 0.00238, nitrogen 0.00089, n-hexane 0.00079, '
          'isobutane 0.0004, n-butane 0.00016, isopentane 0.00014, n-pentane 0.00011; '
          'viscosity from CoolProp\'s approximate mixing rule', 'gas',
          celsius(-55), celsius(225), 213.12, 500.0,
          'gas from the 1-atm dew point (CoolProp) up to 500 K, the lowest upper '
          'limit of its components\' models (isopentane)'),
    Entry('water', 'Water', 'Water and solutions', 'HEOS::Water', 'H2O', 'liquid',
          278.15, 368.15, 273.16, 373.0, HISTORICAL, step_k=1),
    Entry('sea_water', 'Sea water (35 g/kg)', 'Water and solutions', 'INCOMP::MITSW[0.035]',
          'Sea water, salinity 35 g/kg', 'liquid',
          celsius(4), celsius(95), 271.23, WATER_BOILING_K,
          'liquid from the freezing point of sea water of salinity 35 at 1 atm '
          '(-1.92 C, UNESCO 1983 formula) to water\'s 1-atm boiling point, below '
          'sea water\'s own'),
    Entry('ethylene_glycol_30', 'Ethylene glycol–water 30 %', 'Water and solutions',
          'INCOMP::MEG[0.3]', 'Ethylene glycol 30 % by mass in water', 'liquid',
          celsius(-9), celsius(95), 258.58, WATER_BOILING_K, SOLUTION),
    Entry('ethylene_glycol_50', 'Ethylene glycol–water 50 %', 'Water and solutions',
          'INCOMP::MEG[0.5]', 'Ethylene glycol 50 % by mass in water', 'liquid',
          celsius(-30), celsius(95), 237.17, WATER_BOILING_K, SOLUTION),
    Entry('propylene_glycol_30', 'Propylene glycol–water 30 %', 'Water and solutions',
          'INCOMP::MPG[0.3]', 'Propylene glycol 30 % by mass in water', 'liquid',
          celsius(-7), celsius(95), 260.37, WATER_BOILING_K, SOLUTION),
    Entry('propylene_glycol_50', 'Propylene glycol–water 50 %', 'Water and solutions',
          'INCOMP::MPG[0.5]', 'Propylene glycol 50 % by mass in water', 'liquid',
          celsius(-27), celsius(95), 240.97, WATER_BOILING_K, SOLUTION),
    Entry('glycerol_50', 'Glycerol–water 50 %', 'Water and solutions',
          'INCOMP::MGL[0.5]', 'Glycerol 50 % by mass in water', 'liquid',
          celsius(-18), celsius(40), 249.97, WATER_BOILING_K,
          SOLUTION + '; CoolProp\'s fit ends at 40 C'),
    Entry('solar_salt', 'Solar salt (60 % NaNO3, 40 % KNO3)', 'Molten salt', 'INCOMP::NaK',
          'NaNO3 60 %, KNO3 40 % by mass (not the sodium-potassium alloy)', 'liquid',
          celsius(300), celsius(595), 511.15, 873.15,
          'liquid from the liquidus (238 C, Zavoico 2001, SAND2001-2100) to 600 C, '
          'the upper limit of CoolProp\'s fit and of the salt\'s thermal stability'),
    Entry('liquid_sodium', 'Liquid sodium', 'Liquid metal', 'INCOMP::LiqNa', 'Na', 'liquid',
          400.0, 1000.0, 370.96, 1156.0, SODIUM_BOUNDS, step_k=1),
    Entry('ethanol', 'Ethanol', 'Fuel and solvent', 'HEOS::Ethanol', 'C2H5OH', 'liquid',
          celsius(-109), celsius(73), 159.1, 351.57, LIQUID),
    Entry('methanol', 'Methanol', 'Fuel and solvent', 'HEOS::Methanol', 'CH3OH', 'liquid',
          celsius(-92), celsius(59), 175.61, 337.63, LIQUID),
    Entry('n_heptane', 'n-Heptane (gasoline stand-in)', 'Fuel and solvent', 'HEOS::n-Heptane',
          'n-C7H16; a stand-in for gasoline, not gasoline', 'liquid',
          celsius(-85), celsius(93), 182.55, 371.53, LIQUID),
    Entry('n_dodecane', 'n-Dodecane (diesel and jet fuel stand-in)', 'Fuel and solvent',
          'HEOS::n-Dodecane', 'n-C12H26; a stand-in for diesel and jet fuel, not those fuels',
          'liquid', celsius(-4), celsius(211), 263.6, 489.44, LIQUID),
]


# The properties every table gives, as its sources name them.
PROPERTIES = ('density', 'dynamic_viscosity')
# CoolProp's INCOMP::LiqNa data (dev/incompressible_liquids/CPIncomp/
# PureFluids.py, class LiquidSodium) gives "LiqNa" as its reference, which
# names no publication. Its 22 points, 400 to 2500 K, are the recommended
# values of this report to the digits given: density from its Eq. (1) of
# section 1.3.1 and viscosity from Eq. (1) of section 2.2 (and conductivity
# from section 2.1); src/default_fluids.rs checks the table against the first
# two.
SODIUM = dict(
    key='Fink-ANL-1995',
    short='Fink and Leibowitz (1995)',
    citation='J. K. Fink and L. Leibowitz (1995). Thermodynamic and Transport Properties '
             'of Sodium Liquid and Vapor. Report ANL/RE-95/2, Argonne National Laboratory.',
    doi='10.2172/94649',
    url='https://www.osti.gov/biblio/94649',
    note='CoolProp records no reference for INCOMP::LiqNa; its data matches this '
         'report\'s recommended values',
)
# Corrections to CoolProp's BibTeX library, by key: each DOI was checked
# with Crossref and each link opened. Where the library has no DOI or link,
# one is added; where its entry is outdated, it is replaced. The key stays
# CoolProp's, so a table still names the entry CoolProp cites.
CORRECTIONS = {
    # CoolProp cites the 2020 preprint; the equation was published in 2023
    # with an added author and a new title.
    'Gao-JPCRD-2020': dict(
        short='Gao et al. (2023)',
        citation='K. Gao, J. Wu, I. H. Bell, A. H. Harvey and E. W. Lemmon (2023). A '
                 'Reference Equation of State with an Associating Term for the '
                 'Thermodynamic Properties of Ammonia. J. Phys. Chem. Ref. Data 52, 013102.',
        doi='10.1063/5.0128269',
        note='CoolProp cites this equation as a 2020 preprint (Gao, Wu, Bell and Lemmon); '
             'this is the published paper',
    ),
    'Arp-NIST-1998': dict(doi='10.6028/NIST.TN.1334'),
    # Unpublished in 2019 (CoolProp: "coefficients from REFPROP 10 with
    # permission"); NIST IR 8474 documents that equation.
    'OrtizVega-JPCRD-2019': dict(
        doi='10.6028/NIST.IR.8474',
        note='unpublished when CoolProp took its coefficients; documented in D. O. Ortiz '
             'Vega, K. R. Hall, J. C. Holste, A. H. Harvey and E. W. Lemmon (2023), An '
             'Equation of State for the Thermodynamic Properties of Helium, NIST IR 8474',
    ),
    # No DOI in Crossref: CoolProp gives the journal but no volume or pages.
    'Thol-FPE-2019-alkanes-pentane': dict(
        url=f'https://github.com/CoolProp/CoolProp/blob/v{VERSION}/'
            'CoolPropBibTeXLibrary.bib#L3257',
        note='no DOI found; the link is CoolProp\'s entry, which gives no volume or pages',
    ),
    'Thol-FPE-2019-alkanes-hexane': dict(
        url=f'https://github.com/CoolProp/CoolProp/blob/v{VERSION}/'
            'CoolPropBibTeXLibrary.bib#L3264',
        note='no DOI found; the link is CoolProp\'s entry, which gives no volume or pages',
    ),
    'Gernert-Thesis-2013': dict(
        url='https://hss-opus.ub.ruhr-uni-bochum.de/opus4/frontdoor/index/index/docId/3673',
    ),
    # A book with no DOI, and no publisher or ISBN page that could be
    # checked; the link is the author's paper introducing it.
    'Melinder2010': dict(
        url='https://doi.org/10.1016/j.ijrefrig.2010.07.014',
        note='the book has no DOI; the link is the author\'s paper introducing it, '
             'Int. J. Refrig. 33 (2010) 1506–1512',
    ),
    'deReuck-BOOK-1993': dict(
        url='https://openlibrary.org/books/OL16520121M',
        note='ISBN 0-632-03455-6, IUPAC Chemical Data Series 38',
    ),
}
PAIRS = ('binary-pair parameters of CoolProp\'s mixture model, which combines the '
         'components\' equations of state')
MIXING_RULE = ('CoolProp\'s approximate mixing rule: the mole-fraction-weighted mean of '
               'the logarithms of the components\' viscosities')
# LaTeX in CoolProp's BibTeX library, as plain text.
LATEX = [
    (r'{\AA}', 'Å'), (r'\AA', 'Å'), (r'\ss', 'ß'), (r'\o', 'ø'), (r'\&', '&'), (r'--', '–'),
]
ACCENTS = {"'": '\u0301', '"': '\u0308', '`': '\u0300', '^': '\u0302', '~': '\u0303',
           'c': '\u0327', 'v': '\u030c'}


def parse_bibtex(text):
    """The entries of a BibTeX text: key → (type, fields with lower-case names)."""
    entries = {}
    for match in re.finditer(r'^@(\w+)\{([^,\s]+),', text, re.M):
        kind, key, i = match[1].lower(), match[2], match.end()
        fields, depth, start = {}, 1, i
        while depth:
            c = text[i]
            depth += {'{': 1, '}': -1}.get(c, 0)
            i += 1
        body = text[start:i - 1]
        for field in re.finditer(r'(\w+)\s*=\s*\{', body):
            j, depth = field.end(), 1
            while depth:
                depth += {'{': 1, '}': -1}.get(body[j], 0)
                j += 1
            fields[field[1].lower()] = body[field.end():j - 1]
        entries[key] = (kind, fields)
    return entries


def plain(text):
    """BibTeX field text as plain text; an error if any markup is left."""
    import unicodedata
    for latex, char in LATEX:
        text = text.replace(latex, char)
    text = re.sub(r'\\([\'"`^~cv])\s*\{?(\w)\}?',
                  lambda m: unicodedata.normalize('NFC', m[2] + ACCENTS[m[1]]), text)
    text = ' '.join(text.replace('{', '').replace('}', '').split())
    if '\\' in text:
        raise ValueError(f'unconverted LaTeX in {text!r}')
    return text


def surname(author):
    """An author's family name: "Last, First" or "First [von] Last [Jr.]"."""
    if ',' in author:
        return author.split(',')[0].strip()
    words = [w for w in author.split() if w not in ('Jr.', 'II', 'III', 'IV', 'V')]
    last = len(words) - 1
    while last > 0 and words[last - 1][0].islower():
        last -= 1
    return ' '.join(words[last:])


def citation(bib, key):
    """One source as the tables record it: key, short form, full citation,
    and DOI and URL where the entry gives them."""
    kind, f = bib[key]
    authors = [a.strip() for a in plain(f['author']).split(' and ')]
    year = plain(f['year'])
    names = [surname(a) for a in authors]
    if len(names) == 1:
        short = names[0]
    elif len(names) == 2:
        short = f'{names[0]} and {names[1]}'
    else:
        short = f'{names[0]} et al.'

    def field(name):
        return plain(f.get(name, ''))

    if kind == 'article':
        where = ' '.join(p for p in (field('journal'), field('volume')) if p)
        if 'pages' in f:
            where += ', ' + field('pages').replace('-', '–')
    elif kind == 'phdthesis':
        where = f"Dissertation, {field('school')}"
    elif kind == 'techreport':
        where = ', '.join(p for p in (field('number'), field('institution')) if p)
    else:
        where = field('publisher')
    listed = authors[0] if len(authors) == 1 else \
        ', '.join(authors[:-1]) + ' and ' + authors[-1]
    text = f"{listed} ({year}). {field('title').rstrip('.')}."
    if where:
        text += f" {where.rstrip('.')}."
    out = dict(key=key, short=f'{short} ({year})', citation=text)
    if f.get('doi'):
        out['doi'] = plain(f['doi'])
    if f.get('url'):
        out['url'] = plain(f['url'])
    return {**out, **CORRECTIONS.get(key, {})}


def incompressible_references():
    """name → reference, from the incompressible fluid data built into
    CoolProp's extension module (JSON arrays of fluids)."""
    import CoolProp.CoolProp as module
    data = Path(module.__file__).read_bytes()
    out, i = {}, 0
    while (i := data.find(b'[{"', i)) >= 0:
        end = data.find(b'\0', i)
        try:
            fluids = json.loads(data[i:end].decode())
        except ValueError:
            fluids = []
        for fluid in fluids if isinstance(fluids, list) else []:
            if isinstance(fluid, dict) and 'name' in fluid and 'reference' in fluid:
                out[fluid['name']] = fluid['reference']
        i = end
    return out


def sources(entry, bib, incompressible):
    """Each property's primary sources for entry, in a fixed order."""
    from CoolProp.CoolProp import AbstractState, get_fluid_param_string, \
        get_mixture_binary_pair_data
    backend, name = entry.fluid.split('::')
    if backend == 'INCOMP':
        reference = incompressible[name.split('[')[0]]
        if entry.id == 'liquid_sodium':
            if reference in bib:
                raise ValueError('INCOMP::LiqNa now has a reference; use it')
            found = SODIUM
        else:
            found = citation(bib, reference)
        return [dict(property=p, **found) for p in PROPERTIES]

    def keys(fluid, what):
        return [k.strip() for k in get_fluid_param_string(fluid, f'BibTeX-{what}').split(',')]

    if not name.endswith('.mix'):
        return [dict(property=p, **citation(bib, k))
                for p, what in zip(PROPERTIES, ('EOS', 'VISCOSITY')) for k in keys(name, what)]
    components = AbstractState('HEOS', name).fluid_names()
    cas = [get_fluid_param_string(c, 'CAS') for c in components]
    density = [k for c in components for k in keys(c, 'EOS')]
    pairs = []
    for i, a in enumerate(cas):
        for b in cas[i + 1:]:
            for pair in ((a, b), (b, a)):
                try:
                    pairs.append(get_mixture_binary_pair_data(*pair, 'BibTeX'))
                    break
                except RuntimeError:  # CoolProp stores each pair one way round.
                    continue
            else:
                raise ValueError(f'{name}: no binary-pair data for {a} and {b}')
    viscosity = [k for c in components for k in keys(c, 'VISCOSITY')]
    out = [dict(property='density', **citation(bib, k)) for k in dict.fromkeys(density)]
    out += [dict(property='density', **citation(bib, k), note=PAIRS)
            for k in dict.fromkeys(pairs) if k not in density]
    out += [dict(property='dynamic_viscosity', **citation(bib, k), note=MIXING_RULE)
            for k in dict.fromkeys(viscosity)]
    return out


def distinguish(cited_by):
    """Short forms made unique across every table: where different sources
    share one ("Buecker and Wagner (2006)"), each gets a letter after the
    year, in the order of their keys."""
    keys_of = {}
    for cited in cited_by.values():
        for s in cited:
            keys_of.setdefault(s['short'], set()).add(s['key'])
    renamed = {}
    for short, keys in keys_of.items():
        if len(keys) > 1:
            for letter, key in zip('abcdefgh', sorted(keys)):
                renamed[key] = f'{short[:-1]}{letter})'
    return {fid: [{**s, 'short': renamed.get(s['key'], s['short'])} for s in cited]
            for fid, cited in cited_by.items()}


def props(fluid, t):
    """Density and dynamic viscosity at temperature t (K) and 1 atm."""
    rho = PropsSI('Dmass', 'T', t, 'P', PRESSURE_PA, fluid)
    mu = PropsSI('V', 'T', t, 'P', PRESSURE_PA, fluid)
    if not all(math.isfinite(v) and v > 0 for v in (rho, mu)):
        raise ValueError(f'{fluid} at {t} K: density {rho}, viscosity {mu}')
    return rho, mu


def midpoint_errors(fluid, a, b):
    """Relative errors of linear interpolation halfway between a and b (K)."""
    ends = props(fluid, a), props(fluid, b)
    exact = props(fluid, (a + b) / 2)
    return [abs((ends[0][j] + ends[1][j]) / 2 - exact[j]) / exact[j] for j in (0, 1)]


def temperatures(entry):
    """The sample temperatures: a fixed step, or the largest step of STEPS
    that keeps each interval within WORKING_ERROR, on whole multiples of
    that step in Celsius."""
    if entry.step_k is not None:
        count = math.ceil(round((entry.last_k - entry.first_k) / entry.step_k, 6))
        inner = [round(entry.first_k + i * entry.step_k, 6) for i in range(1, count)]
        return [entry.first_k, *inner, entry.last_k]
    points = [entry.first_k]
    while (t := points[-1]) < entry.last_k:
        for step in STEPS:
            multiple = math.floor(round((t - 273.15) / step, 6)) + 1
            after = min(celsius(multiple * step), entry.last_k)
            if max(midpoint_errors(entry.fluid, t, after)) <= WORKING_ERROR:
                break
        points.append(after)
    return points


def table(entry):
    """The samples and the maximum midpoint interpolation errors (density, viscosity)."""
    if not entry.single_phase_min_k < entry.first_k < entry.last_k < entry.single_phase_max_k:
        raise ValueError(f'{entry.id}: samples outside the single-phase bounds')
    points = temperatures(entry)
    samples = []
    for t in points:
        rho, mu = props(entry.fluid, t)
        samples.append(dict(temperature_k=t, density_kg_m3=rho, dynamic_viscosity_pa_s=mu))
    errors = [0.0, 0.0]
    for a, b in zip(points, points[1:]):
        errors = [max(e, f) for e, f in zip(errors, midpoint_errors(entry.fluid, a, b))]
    if max(errors) > MAX_MIDPOINT_ERROR:
        raise ValueError(f'{entry.id}: midpoint error {errors} over {MAX_MIDPOINT_ERROR}')
    steps = [round(b - a, 6) for a, b in zip(points, points[1:])]
    return samples, errors, steps


def main(root=ROOT):
    if CoolProp is None or CoolProp.__version__ != VERSION:
        found = CoolProp.__version__ if CoolProp else 'none'
        sys.exit(f'CoolProp {VERSION} is required, found {found}')
    revision = CoolProp.__gitrevision__
    bib_path = Path(CoolProp.__file__).parent / 'CoolPropBibTeXLibrary.bib'
    bib = parse_bibtex(bib_path.read_text(encoding='utf-8'))
    incompressible = incompressible_references()
    cited_by = distinguish({entry.id: sources(entry, bib, incompressible) for entry in ENTRIES})
    library = []
    for entry in ENTRIES:
        cited = cited_by[entry.id]
        samples, errors, steps = table(entry)
        definition = dict(
            schema_version=1,
            id=entry.id,
            composition=entry.composition,
            source=f'CoolProp {VERSION} ({revision}); {entry.fluid}; '
                   f'https://github.com/CoolProp/CoolProp/tree/v{VERSION}; {entry.bounds}',
            redistribution=REDISTRIBUTION,
            sources=cited,
            phase=entry.phase,
            pressure_pa=PRESSURE_PA,
            single_phase_min_k=entry.single_phase_min_k,
            single_phase_max_k=entry.single_phase_max_k,
            samples=samples,
        )
        (root / f'{entry.id}.json').write_text(
            json.dumps(definition, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')
        library.append(dict(
            id=entry.id,
            name=entry.name,
            group=entry.group,
            source=entry.fluid,
            sources=cited,
            coolprop_version=VERSION,
            coolprop_revision=revision,
            phase=entry.phase,
            single_phase_min_k=entry.single_phase_min_k,
            single_phase_max_k=entry.single_phase_max_k,
            first_k=entry.first_k,
            last_k=entry.last_k,
            min_step_k=min(steps),
            max_step_k=max(steps),
            max_midpoint_error_density=errors[0],
            max_midpoint_error_viscosity=errors[1],
        ))
        print(f'{entry.id}: {len(samples)} samples, steps {min(steps)} to {max(steps)} K, '
              f'midpoint errors density {errors[0]:.2e}, viscosity {errors[1]:.2e}')
    index = dict(
        schema_version=1,
        pressure_pa=PRESSURE_PA,
        max_midpoint_error=MAX_MIDPOINT_ERROR,
        fluids=library,
    )
    (root / 'library.json').write_text(json.dumps(index, indent=2, ensure_ascii=False) + '\n',
                                     encoding='utf-8')


if __name__ == '__main__':
    main()
