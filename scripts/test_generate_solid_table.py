import json
import unittest
from pathlib import Path

import generate_solid_table as g

ROOT = Path(__file__).resolve().parents[1]

SAMPLE = """# Default solid library

| Key | Upstream source | Link | Licence |
|---|---|---|---|
| M | Handbook M | https://example.org/m | public |
| N | Data N | https://example.org/n | public |
| D | Wikidata | https://www.wikidata.org/wiki/{item} | CC0 |

## First version (2 solids)

| # | Solid | Group | Grade | ρ | k | cp | Notes |
|---|---|---|---|---|---|---|---|
| 1 | Carbon steel AISI 1025 | Metal | AMS 5046 | 7861 (M) | 51.9 at 0 °C (M) | — | |
| 2 | Zinc, 12 % pure | Metal | pure | 7133 (D Q758, check) | 0.60 through, 0.85 in-plane (N, G-10 data) | 388 (D Q758, check) | Note text |
"""


class GenerateSolidTable(unittest.TestCase):
    def test_values_are_copied_exactly_with_their_source(self):
        solids = g.generate(SAMPLE)["solids"]
        steel, zinc = solids
        self.assertEqual(steel["id"], "carbon-steel-aisi-1025")
        self.assertEqual(steel["density_kg_m3"]["value"], 7861)
        self.assertIsInstance(steel["density_kg_m3"]["value"], int)
        self.assertEqual(steel["density_kg_m3"]["source"], "M")
        self.assertEqual(steel["conductivity_w_m_k"]["value"], 51.9)
        self.assertEqual(steel["conductivity_w_m_k"]["qualifier"], "at 0 °C")
        self.assertEqual(steel["conductivity_w_m_k"]["text"], "51.9 at 0 °C (M)")
        self.assertFalse(steel["check"])
        self.assertEqual(zinc["id"], "zinc-12-percent-pure")
        self.assertEqual(zinc["conductivity_w_m_k"]["value"], 0.60)
        self.assertEqual(zinc["conductivity_w_m_k"]["qualifier"], "through, 0.85 in-plane")
        self.assertEqual(zinc["conductivity_w_m_k"]["source_note"], "G-10 data")
        self.assertEqual(zinc["notes"], "Note text")

    def test_gaps_stay_empty_and_are_never_filled(self):
        steel = g.generate(SAMPLE)["solids"][0]
        self.assertIsNone(steel["specific_heat_j_kg_k"])

    def test_check_flags_are_recorded_per_value_and_row(self):
        zinc = g.generate(SAMPLE)["solids"][1]
        self.assertTrue(zinc["density_kg_m3"]["check"])
        self.assertTrue(zinc["specific_heat_j_kg_k"]["check"])
        self.assertFalse(zinc["conductivity_w_m_k"]["check"])
        self.assertTrue(zinc["check"])

    def test_density_is_required_and_keys_must_be_known(self):
        with self.assertRaises(ValueError):
            g.generate(SAMPLE.replace("7861 (M)", "—"))
        with self.assertRaises(ValueError):
            g.generate(SAMPLE.replace("7861 (M)", "7861 (Q)"))
        with self.assertRaises(ValueError):
            g.generate(SAMPLE.replace("7861 (M)", "about 7861"))

    def test_each_value_links_to_its_source(self):
        document = g.generate(SAMPLE)
        self.assertEqual(document["sources"]["M"]["link"], "https://example.org/m")
        steel, zinc = document["solids"]
        self.assertEqual(steel["density_kg_m3"]["url"], "https://example.org/m")
        self.assertEqual(steel["density_kg_m3"]["item"], "")
        # A source whose link names an item: each value gives its own.
        self.assertEqual(zinc["density_kg_m3"]["source"], "D")
        self.assertEqual(zinc["density_kg_m3"]["item"], "Q758")
        self.assertEqual(zinc["density_kg_m3"]["url"], "https://www.wikidata.org/wiki/Q758")
        self.assertEqual(zinc["density_kg_m3"]["text"], "7133 (D Q758, check)")
        self.assertEqual(zinc["conductivity_w_m_k"]["url"], "https://example.org/n")

    def test_a_value_without_its_item_or_a_source_without_a_link_is_an_error(self):
        with self.assertRaises(ValueError):
            g.generate(SAMPLE.replace("7133 (D Q758, check)", "7133 (D, check)"))
        with self.assertRaises(ValueError):
            g.generate(SAMPLE.replace("7861 (M)", "7861 (M Q1)"))
        with self.assertRaises(ValueError):
            g.generate(SAMPLE.replace("https://example.org/m", "—"))

    def test_every_value_of_the_real_table_cites_a_reachable_source(self):
        document = g.generate(g.DOC.read_text(encoding="utf-8"))
        for key, source in document["sources"].items():
            with self.subTest(key):
                self.assertTrue(source["source"].strip())
                self.assertTrue(source["licence"].strip())
                self.assertRegex(source["link"], r"^https://")
        for solid in document["solids"]:
            for prop, _ in g.PROPERTIES:
                v = solid[prop]
                if v is None:
                    continue
                with self.subTest(solid["id"], prop=prop):
                    self.assertIn(v["source"], document["sources"])
                    self.assertRegex(v["url"], r"^https://[^{}\s]+$")
        by_id = {s["id"]: s for s in document["solids"]}
        # Each handbook value names its handbook.
        self.assertEqual(by_id["copper-oxygen-free"]["density_kg_m3"]["source"], "H698")
        self.assertEqual(by_id["aluminium-7075-t6"]["conductivity_w_m_k"]["source"], "H694")
        self.assertEqual(by_id["fused-silica"]["density_kg_m3"]["source"], "H722")
        self.assertEqual(
            by_id["fr-4-laminate-bare-no-copper"]["density_kg_m3"]["source"], "H700"
        )
        self.assertEqual(
            by_id["silicon"]["conductivity_w_m_k"]["url"], "https://www.wikidata.org/wiki/Q670"
        )

    def test_the_real_table_has_42_solids_and_the_committed_file_is_current(self):
        text = g.DOC.read_text(encoding="utf-8")
        document = g.generate(text)
        solids = document["solids"]
        self.assertEqual(len(solids), 42)
        self.assertEqual(len({s["id"] for s in solids}), 42)
        by_id = {s["id"]: s for s in solids}
        self.assertEqual(by_id["aluminium-6061-t6"]["density_kg_m3"]["value"], 2713)
        self.assertEqual(by_id["aluminium-6061-t6"]["conductivity_w_m_k"]["value"], 154)
        self.assertEqual(by_id["polyurethane-foam-rigid"]["conductivity_w_m_k"]["value"], 0.039)
        self.assertIsNone(by_id["magnesium-alloy-az31b"]["conductivity_w_m_k"])
        self.assertIsNone(by_id["magnesium-alloy-az31b"]["specific_heat_j_kg_k"])
        self.assertTrue(by_id["silicon"]["check"])
        self.assertFalse(by_id["stainless-steel-304"]["check"])
        self.assertEqual(
            sorted(s["number"] for s in solids if s["check"]), [2, 11, 19, 25]
        )
        committed = json.loads((ROOT / "data/solids/default-solids.json").read_text())
        self.assertEqual(committed, document, "run scripts/generate_solid_table.py")
        self.assertEqual(g.main(["--check"]), 0)


if __name__ == "__main__":
    unittest.main()
