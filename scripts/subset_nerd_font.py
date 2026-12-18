"""Generate AxSSH's fallback from the pinned Nerd Fonts catalog and release ZIP."""

import argparse
import io
import json
from pathlib import Path
from zipfile import ZipFile

from fontTools import subset
from fontTools.ttLib import TTFont


VERSION = "3.5.1"
FAMILY = "AxSSH Nerd Font Fallback"
ASSETS = Path(__file__).resolve().parents[1] / "assets/fonts"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("catalog", type=Path)
    parser.add_argument("symbols_zip", type=Path)
    args = parser.parse_args()

    catalog = json.loads(args.catalog.read_text(encoding="utf-8"))
    if catalog.pop("METADATA")["version"] != VERSION:
        parser.error(f"expected Nerd Fonts catalog {VERSION}")
    points = {int(entry["code"], 16) for entry in catalog.values()}
    coverage = []
    for weight in ("Regular", "Bold"):
        with TTFont(ASSETS / f"MapleMono-NF-CN-{weight}.ttf") as maple:
            coverage.append(set(maple.getBestCmap()))
    missing = points - set.intersection(*coverage)

    with ZipFile(args.symbols_zip) as release:
        data = release.read("SymbolsNerdFontMono-Regular.ttf")
    font = TTFont(io.BytesIO(data), recalcTimestamp=False)
    if not font["name"].getDebugName(5).endswith(f"Nerd Fonts {VERSION}"):
        parser.error(f"expected the Symbols Nerd Font Mono {VERSION} release")
    if not missing <= font.getBestCmap().keys():
        parser.error("source font does not cover the entire catalog gap")

    options = subset.Options()
    options.name_IDs = ["*"]  # Preserve copyright, version, and license records.
    subsetter = subset.Subsetter(options=options)
    subsetter.populate(unicodes=missing)
    subsetter.subset(font)
    names = {
        1: FAMILY,
        3: f"AxSSH-NerdFontFallback-{VERSION}",
        4: f"{FAMILY} Regular",
        6: "AxSSH-NerdFontFallback-Regular",
        16: FAMILY,
        18: f"{FAMILY} Regular",
        21: FAMILY,
    }
    for record in font["name"].names:
        if record.nameID in names:
            record.string = names[record.nameID].encode(record.getEncoding())
    if set(font.getBestCmap()) != missing:
        parser.error("generated cmap differs from the catalog gap")
    target = ASSETS / "AxSSH-NerdFontFallback-Regular.ttf"
    font.save(target)
    print(f"{target.name} includes {len(missing)} code points ({target.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
