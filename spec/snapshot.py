"""Verify the local snapshot offline, or refresh from pinned HL7 sources."""

import argparse
import hashlib
import re
from pathlib import Path
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parent
REVISION = "0e05192d78266c6f4cf1dee7bd27414cf8143133"
BLOBS = {
    "images/fhirpath.g4": "18f43156b0d9d24504e87c383727233ee7f11f07",
    "pages/appendices.md": "6b6dcffb43a5f2d2373a888c05e1e9ba7c5d7643",
    "pages/changes.md": "55e468fb6a22114cea969765c530adce2fd2a7c6",
    "pages/conformance.md": "edb0428246af109b5c650fa0259f5b15772969e7",
    "pages/grammar.md": "61b6180a6fceff288318a7746c546faebcb0c48e",
    "pages/index.md": "ec423daa678e1f4c349d3b811df8aa3008b82442",
    "pages/tests.md": "3bb6c7b37e453ef7334bceb709919621736d7f48",
}
INDEX = "fhirpath-2026.md"


def sources(refresh):
    files = {}
    for path, expected in BLOBS.items():
        name = INDEX if path == "pages/index.md" else Path(path).name
        if refresh:
            url = f"https://raw.githubusercontent.com/HL7/FHIRPath/{REVISION}/input/{path}"
            with urlopen(url, timeout=30) as response:
                data = response.read()
        else:
            data = (ROOT / name).read_bytes()
        blob = f"blob {len(data)}\0".encode() + data
        if hashlib.sha1(blob).hexdigest() != expected:
            raise SystemExit(f"Git blob mismatch for {name} at {REVISION}")
        files[name] = data
    return files


def split_sections(files):
    counters = []
    result = {}
    for page in (INDEX, "appendices.md"):
        text = files[page].decode()
        headings = list(re.finditer(r"^(#+) (.*)", text, re.MULTILINE))
        for i, heading in enumerate(headings):
            level = len(heading[1])
            counters = (counters + [0] * level)[:level]
            counters[-1] += 1
            number = ".".join(map(str, counters))
            slug = re.sub("[^a-z0-9]+", "-", heading[2].lower()).strip("-")
            end = headings[i + 1].start() if i + 1 < len(headings) else len(text)
            result[f"§{number}-{slug}.md"] = text[heading.start():end].strip().encode()
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--refresh", action="store_true", help="Download and regenerate")
    args = parser.parse_args()
    files = sources(args.refresh)
    sections = split_sections(files)
    stale = {p.name for p in ROOT.glob("§[0-9]*-*.md")} - sections.keys()
    changed = []
    for name, data in {**files, **sections}.items():
        dest = ROOT / name
        if not dest.exists() or dest.read_bytes() != data:
            if args.refresh:
                dest.write_bytes(data)
            changed.append(name)
    if args.refresh:
        for name in stale:
            (ROOT / name).unlink()
    elif changed or stale:
        raise SystemExit("Snapshot drift: " + ", ".join(sorted(stale | set(changed))))
    print(f"HL7/FHIRPath {REVISION}: {len(files)} sources, {len(sections)} sections")


if __name__ == "__main__":
    main()
