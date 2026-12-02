"""Tests for the fluid-table generator. The entry checks run without CoolProp;
regeneration runs only where CoolProp 7.2.0 is installed."""
import json
import tempfile
import unittest
from pathlib import Path

import generate_fluid_tables as g

DATA = Path(__file__).resolve().parents[1] / 'data' / 'fluids'
HISTORICAL = {'water', 'dry_air', 'liquid_sodium'}
# Bounds that are a limit of CoolProp's model, not a phase change, may be
# closer than the margin: CO2's lower limit and every gas's upper limit.
MODEL_LIMIT_LOW = {'carbon_dioxide'}
# At least 5 K from a phase change, to the nearest 0.05 K: 95 °C, the water
# table's top, is 4.97 K below water's boiling point (solutions boil higher).
MARGIN_K = 4.95


PROPERTIES = ('density', 'dynamic_viscosity')

SAMPLE_BIB = r"""
@Article{Wagner-JPCRD-2002,
  Title                    = {{The IAPWS Formulation 1995 for Water}},
  Author                   = {W. Wagner and A. Pru\ss},
  Journal                  = {J. Phys. Chem. Ref. Data},
  Year                     = {2002},
  Pages                    = {387--535},
  Volume                   = {31},

  Doi                      = {10.1063/1.1461829},
  Owner                    = {Belli}
}
@Book{Melinder2010,
  Title                    = {{Properties of Secondary Working Fluids}},
  Author                   = {{\AA}ke Melinder},
  Publisher                = {IIF-IIR Publishing},
  Year                     = {2010}
}
@Article{Gao-JPCRD-2020,
  Title                    = {{Thermodynamic Properties of Ammonia for Temperatures from the Melting Line to 725 K and Pressures to 1000 MPa}},
  Author                   = {K. Gao and J. Wu and I. H. Bell and E. W. Lemmon},
  Journal                  = {J. Phys. Chem. Ref. Data},
  Year                     = {2020},
}
@PhdThesis{Gernert-Thesis-2013,
  Title                    = {{A New Helmholtz Energy Model for Humid Gases and CCS Mixtures}},
  Author                   = {Georg Johannes Gernert},
  School                   = {Ruhr-Universit{\"a}t Bochum},
  Year                     = {2013},
}
@Article{Sharqawy2010,
  Title                    = {Thermophysical properties of seawater},
  Author                   = {Mostafa H. Sharqawy and John H. Lienhard V and Syed M. Zubair},
  Journal                  = {Desalination and Water Treatment},
  Year                     = {2010},
  Pages                    = {354--380},
  Volume                   = {16},
  Doi                      = {10.5004/dwt.2010.1079}
}
@Book{deReuck-BOOK-1993,
  Title                    = {{Methanol Tables}},
  Author                   = {K. M. de Reuck and R. J. B. Craven},
  Publisher                = {Blackwell},
  Year                     = {1993}
}
@TechReport{Zavoico2001,
  Title                    = {{Solar Power Tower Design Basis Document}},
  Author                   = {Alexis B. Zavoico},
  Institution              = {Sandia National Laboratories},
  Year                     = {2001},
  Doi                      = {10.2172/786629},
  Url                      = {http://example.org/report.pdf}
}
@Article{Schmidt-FPE-1985,
  Title                    = {{A New Form of the Equation of State}},
  Author                   = {Schmidt, R. and Wagner, W.},
  Journal                  = {Fluid Phase Equilib.},
  Year                     = {1985},
  Pages                    = {175-200},
  Volume                   = {19}
}
"""


def library():
    return json.loads((DATA / 'library.json').read_text())


class Citations(unittest.TestCase):
    """BibTeX entries become plain-text citations, without CoolProp."""

    def setUp(self):
        self.bib = g.parse_bibtex(SAMPLE_BIB)

    def test_an_article_gives_authors_year_title_journal_and_doi(self):
        s = g.citation(self.bib, 'Wagner-JPCRD-2002')
        self.assertEqual(s['short'], 'Wagner and Pruß (2002)')
        self.assertEqual(s['citation'], 'W. Wagner and A. Pruß (2002). The IAPWS Formulation '
                                        '1995 for Water. J. Phys. Chem. Ref. Data 31, 387–535.')
        self.assertEqual(s['doi'], '10.1063/1.1461829')
        self.assertNotIn('url', s)

    def test_books_reports_and_author_forms(self):
        self.assertEqual(g.citation(self.bib, 'Melinder2010')['citation'],
                         'Åke Melinder (2010). Properties of Secondary Working Fluids. '
                         'IIF-IIR Publishing.')
        self.assertEqual(g.citation(self.bib, 'Melinder2010')['short'], 'Melinder (2010)')
        self.assertEqual(g.citation(self.bib, 'Sharqawy2010')['short'], 'Sharqawy et al. (2010)')
        self.assertEqual(g.citation(self.bib, 'deReuck-BOOK-1993')['short'],
                         'de Reuck and Craven (1993)')
        self.assertEqual(g.citation(self.bib, 'Schmidt-FPE-1985')['short'],
                         'Schmidt and Wagner (1985)')
        # An abbreviated journal ends with one full stop, not two.
        self.assertTrue(g.citation(self.bib, 'Schmidt-FPE-1985')['citation'].endswith(
            'Fluid Phase Equilib. 19, 175–200.'))
        report = g.citation(self.bib, 'Zavoico2001')
        self.assertEqual(report['citation'], 'Alexis B. Zavoico (2001). Solar Power Tower '
                                             'Design Basis Document. Sandia National '
                                             'Laboratories.')
        self.assertEqual(report['url'], 'http://example.org/report.pdf')

    def test_a_thesis_names_its_university(self):
        self.assertEqual(g.citation(self.bib, 'Gernert-Thesis-2013')['citation'],
                         'Georg Johannes Gernert (2013). A New Helmholtz Energy Model for '
                         'Humid Gases and CCS Mixtures. Dissertation, Ruhr-Universität Bochum.')

    def test_corrections_replace_an_outdated_entry(self):
        # CoolProp cites the ammonia equation as a 2020 preprint; the tables
        # cite the published paper (Crossref: 10.1063/5.0128269).
        s = g.citation(self.bib, 'Gao-JPCRD-2020')
        self.assertEqual(s['key'], 'Gao-JPCRD-2020')
        self.assertEqual(s['short'], 'Gao et al. (2023)')
        self.assertEqual(s['citation'], 'K. Gao, J. Wu, I. H. Bell, A. H. Harvey and '
                                        'E. W. Lemmon (2023). A Reference Equation of State '
                                        'with an Associating Term for the Thermodynamic '
                                        'Properties of Ammonia. J. Phys. Chem. Ref. Data 52, '
                                        '013102.')
        self.assertEqual(s['doi'], '10.1063/5.0128269')
        self.assertIn('2020', s['note'])
        # A correction only adds a link where the entry has none.
        self.assertEqual(g.citation(self.bib, 'Melinder2010')['citation'],
                         'Åke Melinder (2010). Properties of Secondary Working Fluids. '
                         'IIF-IIR Publishing.')
        self.assertTrue(g.citation(self.bib, 'Melinder2010')['url'].startswith('https://'))
        for key in g.CORRECTIONS:
            self.assertTrue({'doi', 'url'} & set(g.CORRECTIONS[key]), key)

    def test_shared_short_forms_get_a_letter_after_the_year(self):
        one = dict(property='density', key='B-2006B', short='B and W (2006)', citation='x')
        two = dict(property='density', key='B-2006', short='B and W (2006)', citation='y')
        three = dict(property='density', key='C-2001', short='C (2001)', citation='z')
        out = g.distinguish({'a': [one, three], 'b': [two]})
        self.assertEqual(out['a'][0]['short'], 'B and W (2006b)')
        self.assertEqual(out['b'][0]['short'], 'B and W (2006a)')
        self.assertEqual(out['a'][1]['short'], 'C (2001)')

    def test_an_unknown_key_or_leftover_markup_is_an_error(self):
        with self.assertRaises(KeyError):
            g.citation(self.bib, 'Nobody-2000')
        bad = g.parse_bibtex(SAMPLE_BIB.replace('Pru\\ss', 'Pru\\q{s}'))
        with self.assertRaises(ValueError):
            g.citation(bad, 'Wagner-JPCRD-2002')


class Sources(unittest.TestCase):
    """Every table names the primary literature behind each property."""

    def test_every_fluid_cites_a_source_for_each_property(self):
        for fluid in library()['fluids']:
            with self.subTest(fluid['id']):
                table = json.loads((DATA / f"{fluid['id']}.json").read_text())
                self.assertEqual(table['sources'], fluid['sources'])
                for prop in PROPERTIES:
                    cited = [s for s in fluid['sources'] if s['property'] == prop]
                    self.assertTrue(cited, prop)
                    for s in cited:
                        for field in ('key', 'short', 'citation'):
                            self.assertTrue(s[field].strip(), (prop, field))
                        self.assertNotIn('\\', s['citation'])
                        self.assertNotIn('{', s['citation'])
                self.assertEqual({s['property'] for s in fluid['sources']}, set(PROPERTIES))

    def test_a_short_form_names_one_source_in_every_table(self):
        keys_of = {}
        for fluid in library()['fluids']:
            for s in fluid['sources']:
                keys_of.setdefault(s['short'], set()).add(s['key'])
        self.assertEqual({k: v for k, v in keys_of.items() if len(v) > 1}, {})

    def test_the_named_sources_are_cited(self):
        by_id = {f['id']: f for f in library()['fluids']}

        def keys(fid, prop):
            return [s['key'] for s in by_id[fid]['sources'] if s['property'] == prop]

        self.assertEqual(keys('water', 'density'), ['Wagner-JPCRD-2002'])
        self.assertEqual(keys('water', 'dynamic_viscosity'), ['Huber-JPCRD-2009'])
        for fid in ('ethylene_glycol_30', 'propylene_glycol_50', 'glycerol_50'):
            self.assertEqual(keys(fid, 'density'), ['Melinder2010'])
        sea = by_id['sea_water']['sources'][0]
        self.assertEqual(sea['doi'], '10.5004/dwt.2010.1079')
        self.assertEqual(keys('solar_salt', 'dynamic_viscosity'), ['Zavoico2001'])
        sodium = [s for s in by_id['liquid_sodium']['sources'] if s['property'] == 'density']
        self.assertEqual(sodium[0]['doi'], '10.2172/94649')
        self.assertIn('CoolProp records no reference', sodium[0]['note'])
        ammonia = [s for s in by_id['ammonia']['sources'] if s['property'] == 'density']
        self.assertEqual([s['doi'] for s in ammonia], ['10.1063/5.0128269'])
        self.assertEqual(ammonia[0]['short'], 'Gao et al. (2023)')
        # Every source the tables cite has a DOI or a link.
        unlinked = {s['key'] for f in by_id.values() for s in f['sources']
                    if not s.get('doi') and not s.get('url')}
        self.assertEqual(unlinked, set())
        gas = keys('natural_gas', 'density')
        self.assertIn('Kunz-JCED-2012', gas)
        self.assertIn('Setzmann-JPCRD-1991', gas)
        kunz = [s for s in by_id['natural_gas']['sources'] if s['key'] == 'Kunz-JCED-2012'][0]
        self.assertIn('binary-pair', kunz['note'])
        self.assertIn('mixing rule', [s for s in by_id['natural_gas']['sources']
                                      if s['property'] == 'dynamic_viscosity'][0]['note'])

    def test_only_liquid_sodium_mentions_the_sodium_phase_bounds(self):
        for path in DATA.glob('*.json'):
            if path.name == 'library.json':
                continue
            with self.subTest(path.name):
                text = json.loads(path.read_text())['source']
                self.assertEqual('sodium' in text, path.name == 'liquid_sodium.json', text)


class Entries(unittest.TestCase):
    def test_entries_match_the_committed_index(self):
        fluids = library()['fluids']
        self.assertEqual([e.id for e in g.ENTRIES], [f['id'] for f in fluids])
        for entry, fluid in zip(g.ENTRIES, fluids):
            self.assertEqual(entry.name, fluid['name'])
            self.assertEqual(entry.group, fluid['group'])
            self.assertEqual(entry.fluid, fluid['source'])
            self.assertEqual(entry.first_k, fluid['first_k'])
            self.assertEqual(entry.last_k, fluid['last_k'])
            self.assertEqual(entry.single_phase_min_k, fluid['single_phase_min_k'])
            self.assertEqual(entry.single_phase_max_k, fluid['single_phase_max_k'])
            self.assertLessEqual(fluid['max_midpoint_error_density'], g.MAX_MIDPOINT_ERROR)
            self.assertLessEqual(fluid['max_midpoint_error_viscosity'], g.MAX_MIDPOINT_ERROR)

    def test_every_new_table_keeps_away_from_phase_changes(self):
        for e in g.ENTRIES:
            if e.id in HISTORICAL:
                continue
            with self.subTest(e.id):
                if e.id not in MODEL_LIMIT_LOW:
                    self.assertGreaterEqual(e.first_k - e.single_phase_min_k, MARGIN_K)
                if e.phase != 'gas':
                    self.assertGreaterEqual(e.single_phase_max_k - e.last_k, MARGIN_K)
                self.assertLess(e.single_phase_min_k, e.first_k)
                self.assertLess(e.last_k, e.single_phase_max_k)

    def test_fixed_steps_reproduce_the_historical_temperatures(self):
        for e in g.ENTRIES:
            if e.id not in HISTORICAL:
                continue
            with self.subTest(e.id):
                table = json.loads((DATA / f'{e.id}.json').read_text())
                self.assertEqual(g.temperatures(e), [s['temperature_k'] for s in table['samples']])

    def test_no_entry_uses_the_thin_propylene_glycol_fit(self):
        # INCOMP::MPG2's viscosity is about ten times too low.
        self.assertFalse([e.id for e in g.ENTRIES if e.fluid.startswith('INCOMP::MPG2')])

    def test_celsius_has_no_floating_point_noise(self):
        self.assertEqual(g.celsius(-177), 96.15)
        self.assertEqual(g.celsius(95), 368.15)


@unittest.skipUnless(g.CoolProp is not None and g.CoolProp.__version__ == g.VERSION,
                     'CoolProp 7.2.0 required')
class Regeneration(unittest.TestCase):
    def test_regenerating_reproduces_the_committed_files(self):
        with tempfile.TemporaryDirectory() as td:
            out = Path(td)
            g.main(out)
            made = sorted(p.name for p in out.iterdir())
            self.assertEqual(made, sorted(p.name for p in DATA.iterdir()))
            for name in made:
                self.assertEqual((out / name).read_bytes(), (DATA / name).read_bytes(), name)


if __name__ == '__main__':
    unittest.main()
