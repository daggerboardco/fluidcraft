"""Generate data/solids/default-solids.json from docs/materials/default-solids.md.

The document's "First version" table is the agreed list of Default solids. Each
value is copied exactly as the table gives it, with the key of its source and any
words around it; a cell with no value ("—") stays empty (null). Nothing is filled
in from elsewhere. Every value also gets the link to its source: the source's link,
or, where that link names an item ("{item}", as Wikidata's does), the item the
value's cell gives after the key ("(D Q758)").

    python3 scripts/generate_solid_table.py          # write the JSON file
    python3 scripts/generate_solid_table.py --check  # fail if it is out of date
"""
import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DOC = ROOT / "docs/materials/default-solids.md"
OUT = ROOT / "data/solids/default-solids.json"
TABLE_HEADING = "## First version"
SOURCES_HEADER = ["Key", "Upstream source", "Link", "Licence"]
ITEM = "{item}"
TABLE_HEADER = ["#", "Solid", "Group", "Grade", "ρ", "k", "cp", "Notes"]
EMPTY = "—"
# A number, then optional words, then "(key[, more])" at the end of the cell.
VALUE = re.compile(r"^(?P<number>\d+(?:\.\d+)?)(?P<words>.*?)\s*\((?P<paren>[^()]*)\)$")
PROPERTIES = [
    ("density_kg_m3", "ρ"),
    ("conductivity_w_m_k", "k"),
    ("specific_heat_j_kg_k", "cp"),
]


def cells(line):
    """The cells of one Markdown table row."""
    line = line.strip()
    if not (line.startswith("|") and line.endswith("|")):
        raise ValueError(f"not a table row: {line!r}")
    return [cell.strip() for cell in line[1:-1].split("|")]


def tables(text):
    """Each table of the document: (the heading above it, its rows of cells)."""
    heading, rows, out = "", [], []
    for line in text.splitlines():
        if line.startswith("#"):
            heading = line.strip()
        if line.strip().startswith("|"):
            rows.append(cells(line))
        elif rows:
            out.append((heading, rows))
            rows = []
    if rows:
        out.append((heading, rows))
    return out


def number(text):
    """The number as the table writes it: an int when it has no decimals."""
    return float(text) if "." in text else int(text)


def value(cell, keys):
    """One property cell: None for "—", else its value, source key and words."""
    if cell == EMPTY:
        return None
    match = VALUE.match(cell)
    if not match:
        raise ValueError(f"unreadable value: {cell!r}")
    parts = [p.strip() for p in match["paren"].split(",")]
    source, _, item = parts[0].partition(" ")
    rest = parts[1:]
    if source not in keys:
        raise ValueError(f"unknown source key {source!r} in {cell!r}")
    link = keys[source]["link"]
    if (ITEM in link) != bool(item) or " " in item:
        raise ValueError(f"source {source} needs {'an' if ITEM in link else 'no'} item: {cell!r}")
    check = "check" in rest
    notes = [p for p in rest if p != "check"]
    words = match["words"].strip().lstrip(",").strip()
    return {
        "value": number(match["number"]),
        "source": source,
        "qualifier": words,
        "source_note": ", ".join(notes),
        "check": check,
        "text": cell,
        "item": item,
        "url": link.replace(ITEM, item),
    }


def slug(name):
    """The solid's id: its name in lower case, words joined by hyphens."""
    text = name.lower().replace("%", " percent ")
    return re.sub(r"[^a-z0-9]+", "-", text).strip("-")


def generate(text):
    """The JSON document for the Markdown text of default-solids.md."""
    found = tables(text)
    sources = next((rows for _, rows in found if rows[0] == SOURCES_HEADER), None)
    if sources is None:
        raise ValueError("the source key table is missing")
    keys = {row[0]: {"source": row[1], "link": row[2], "licence": row[3]} for row in sources[2:]}
    for key, source in keys.items():
        if not re.fullmatch(r"https://\S+", source["link"]):
            raise ValueError(f"source {key} needs an https link, not {source['link']!r}")
    table = next(
        (rows for heading, rows in found if heading.startswith(TABLE_HEADING)), None
    )
    if table is None or table[0] != TABLE_HEADER:
        raise ValueError("the First version table is missing or its columns changed")
    solids, ids = [], set()
    for row in table[2:]:
        if len(row) != len(TABLE_HEADER):
            raise ValueError(f"row has {len(row)} cells: {row!r}")
        index, name, group, grade, *props, notes = row
        solid = {
            "number": int(index),
            "id": slug(name),
            "name": name,
            "group": group,
            "grade": grade,
        }
        for (key, _), cell in zip(PROPERTIES, props):
            solid[key] = value(cell, keys)
        if solid["density_kg_m3"] is None:
            raise ValueError(f"{name}: density is required")
        solid["notes"] = notes
        solid["check"] = any(solid[key] and solid[key]["check"] for key, _ in PROPERTIES)
        if solid["id"] in ids:
            raise ValueError(f"duplicate id {solid['id']}")
        ids.add(solid["id"])
        solids.append(solid)
    numbers = [s["number"] for s in solids]
    if numbers != list(range(1, len(solids) + 1)):
        raise ValueError("rows are not numbered 1, 2, 3, …")
    return {
        "schema_version": 1,
        "generated_from": "docs/materials/default-solids.md",
        "generator": "scripts/generate_solid_table.py",
        "temperature_note": "Constant properties at about 20 °C, SI units.",
        "sources": keys,
        "solids": solids,
    }


def render(document):
    return json.dumps(document, indent=2, ensure_ascii=False) + "\n"


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="fail if the file is out of date")
    args = parser.parse_args(argv)
    text = render(generate(DOC.read_text(encoding="utf-8")))
    if args.check:
        current = OUT.read_text(encoding="utf-8") if OUT.is_file() else ""
        if current != text:
            print(f"{OUT.relative_to(ROOT)} is out of date; run {Path(__file__).name}")
            return 1
        return 0
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(text, encoding="utf-8")
    print(f"wrote {OUT.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
