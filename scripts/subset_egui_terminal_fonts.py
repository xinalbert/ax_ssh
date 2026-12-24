"""Build the bundled egui math/graphics and Han fallback faces."""

import argparse
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont


ASSETS = Path(__file__).resolve().parents[1] / "assets/fonts"
SYMBOLS = [
    (0x2070, 0x209F),  # Superscripts and subscripts
    (0x2190, 0x23FF),  # Arrows, mathematical operators, technical symbols
    (0x27C0, 0x2BFF),  # Supplemental operators and arrows, symbols
    (0x1CC00, 0x1CEBF),  # Symbols for Legacy Computing Supplement
    (0x1D400, 0x1D7FF),  # Mathematical Alphanumeric Symbols
    (0x1FB00, 0x1FBFF),  # Symbols for Legacy Computing
]
HAN = [
    (0x3400, 0x4DBF),
    (0x4E00, 0x9FFF),
    (0xF900, 0xFAFF),
    (0x20000, 0x2EE5F),
    (0x2F800, 0x2FA1F),
    (0x30000, 0x3347F),
]


def coverage(filename):
    with TTFont(ASSETS / filename) as font:
        return set(font.getBestCmap())


def generate(source, family, ranges, already_covered, *, version):
    stem = family.replace(" ", "-", 1).replace(" ", "")
    postscript_name = f"{stem}-Regular"
    with TTFont(source, recalcTimestamp=False) as font:
        version_name = font["name"].getDebugName(5)
        if version not in version_name:
            raise ValueError(f"expected {version} in {source}, found {version_name}")
        points = {
            point
            for point in font.getBestCmap().keys() - already_covered
            if any(start <= point <= end for start, end in ranges)
        }
        if not points:
            raise ValueError(f"{source} has no fallback code points")

        options = subset.Options()
        options.name_IDs = ["*"]
        subsetter = subset.Subsetter(options)
        subsetter.populate(unicodes=points)
        subsetter.subset(font)
        # FontTools can retain aliases of included glyphs in a Unicode cmap.
        for table in font["cmap"].tables:
            if table.isUnicode() and table.format != 14:
                table.cmap = {point: glyph for point, glyph in table.cmap.items() if point in points}

        names = {
            1: family,
            3: f"{postscript_name};{version}",
            4: f"{family} Regular",
            6: postscript_name,
            16: family,
            18: f"{family} Regular",
            21: family,
        }
        for record in font["name"].names:
            if record.nameID in names:
                record.string = names[record.nameID].encode(record.getEncoding())
        if "CFF " in font:
            cff = font["CFF "].cff
            cff.fontNames[0] = postscript_name
            top = cff.topDictIndex[0]
            top.FamilyName = family
            top.FullName = f"{family} Regular"

        if set(font.getBestCmap()) != points:
            raise ValueError(f"{family} cmap differs from the requested subset")
        target = ASSETS / f"{postscript_name}{source.suffix}"
        font.save(target)
        print(f"{target.name}: {len(points)} code points, {target.stat().st_size} bytes")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("julia_mono", type=Path)
    parser.add_argument("noto_sans_mono_cjk_sc", type=Path)
    args = parser.parse_args()

    maple = coverage("MapleMono-NF-CN-Regular.ttf")
    jetbrains = coverage("JetBrainsMono-Regular.ttf") & coverage("JetBrainsMono-Bold.ttf")
    generate(
        args.julia_mono,
        "AxSSH Terminal Symbols",
        SYMBOLS,
        maple | jetbrains,
        version="v0.63.2",
    )
    generate(
        args.noto_sans_mono_cjk_sc, "AxSSH Han Fallback", HAN, maple, version="2.004",
    )


if __name__ == "__main__":
    main()
