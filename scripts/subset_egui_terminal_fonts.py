"""Build the bundled egui terminal fallback faces."""

import argparse
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont


ASSETS = Path(__file__).resolve().parents[1] / "assets/fonts"
SYMBOLS = [
    (0x00A0, 0x052F),  # Latin, IPA, Greek and Cyrillic extensions
    (0x0530, 0x058F),  # Armenian
    (0x10A0, 0x10FF),  # Georgian
    (0x16A0, 0x16FF),  # Runic
    (0x1C90, 0x1CBF),  # Georgian Extended
    (0x1D00, 0x1FFF),  # Phonetic extensions and Greek Extended
    (0x2070, 0x218F),  # Superscripts, letterlike symbols, number forms
    (0x2190, 0x23FF),  # Arrows, mathematical operators, technical symbols
    (0x2460, 0x2BFF),  # Enclosed alphanumerics, arrows, symbols
    (0x2D00, 0x2D7F),  # Georgian Supplement and Tifinagh
    (0x1CC00, 0x1CEBF),  # Symbols for Legacy Computing Supplement
    (0x1D400, 0x1D7FF),  # Mathematical Alphanumeric Symbols
    (0x1F0A0, 0x1F0FF),  # Playing cards
    (0x1F100, 0x1F1FF),  # Enclosed Alphanumeric Supplement
    (0x1FB00, 0x1FBFF),  # Symbols for Legacy Computing
]
HAN = [
    (0x3200, 0x33FF),  # Enclosed CJK letters and months
    (0x3400, 0x4DBF),
    (0x4E00, 0x9FFF),
    (0xF900, 0xFAFF),
    (0xFF01, 0xFF60),  # Fullwidth ASCII variants and brackets
    (0xFFE0, 0xFFE6),  # Fullwidth currency and other symbols
    (0x20000, 0x2EE5F),
    (0x2F800, 0x2FA1F),
    (0x30000, 0x3347F),
]
NOTO = {
    "SansHebrew": [(0x0590, 0x05FF), (0xFB1D, 0xFB4F)],
    "SansArabic": [(0x0600, 0x06FF), (0x0750, 0x077F), (0x0870, 0x08FF),
                   (0xFB50, 0xFDFF), (0xFE70, 0xFEFF)],
    "SansSyriac": [(0x0700, 0x074F), (0x0860, 0x086F)],
    "SansThaana": [(0x0780, 0x07BF)],
    "SansDevanagari": [(0x0900, 0x097F), (0xA8E0, 0xA8FF)],
    "SansBengali": [(0x0980, 0x09FF)],
    "SansGurmukhi": [(0x0A00, 0x0A7F)],
    "SansGujarati": [(0x0A80, 0x0AFF)],
    "SansOriya": [(0x0B00, 0x0B7F)],
    "SansTamil": [(0x0B80, 0x0BFF), (0x11FC0, 0x11FFF)],
    "SansTelugu": [(0x0C00, 0x0C7F)],
    "SansKannada": [(0x0C80, 0x0CFF)],
    "SansMalayalam": [(0x0D00, 0x0D7F)],
    "SansSinhala": [(0x0D80, 0x0DFF), (0x111E0, 0x111FF)],
    "SansThai": [(0x0E00, 0x0E7F)],
    "SansLao": [(0x0E80, 0x0EFF)],
    "SerifTibetan": [(0x0F00, 0x0FFF)],
    "SansMyanmar": [(0x1000, 0x109F), (0xA9E0, 0xA9FF), (0xAA60, 0xAA7F)],
    "SansKhmer": [(0x1780, 0x17FF), (0x19E0, 0x19FF)],
    "SansCoptic": [(0x03E2, 0x03EF), (0x2C80, 0x2CFF)],
    "SansGothic": [(0x10330, 0x1034F)],
    "Music": [(0x1D100, 0x1D1FF)],
}


def coverage(filename):
    with TTFont(ASSETS / filename) as font:
        return set(font.getBestCmap())


def generate(source, family, ranges, already_covered, *, version=None):
    stem = family.replace(" ", "-", 1).replace(" ", "")
    postscript_name = f"{stem}-Regular"
    with TTFont(source, recalcTimestamp=False) as font:
        version_name = font["name"].getDebugName(5)
        if version is not None and version not in version_name:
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
        options.layout_features = ["*"]
        subsetter = subset.Subsetter(options)
        subsetter.populate(unicodes=points)
        subsetter.subset(font)
        # FontTools can retain aliases of included glyphs in a Unicode cmap.
        for table in font["cmap"].tables:
            if table.isUnicode() and table.format != 14:
                table.cmap = {point: glyph for point, glyph in table.cmap.items() if point in points}

        names = {
            1: family,
            3: f"{postscript_name};{version or version_name}",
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
    parser.add_argument("--noto-source-dir", type=Path,
                        help="directory containing the static Noto faces")
    args = parser.parse_args()

    maple = coverage("MapleMono-NF-CN-Regular.ttf")
    jetbrains = coverage("JetBrainsMono-Regular.ttf") & coverage("JetBrainsMono-Bold.ttf")
    generate(
        args.julia_mono,
        "AxSSH Terminal Symbols",
        SYMBOLS,
        (maple | jetbrains) - set(range(0x2150, 0x2190)),
        version="v0.63.2",
    )
    generate(
        args.noto_sans_mono_cjk_sc, "AxSSH Han Fallback", HAN, maple, version="2.004",
    )
    if args.noto_source_dir is not None:
        for face, ranges in NOTO.items():
            generate(args.noto_source_dir / f"Noto{face}-Regular.ttf",
                     f"AxSSH {face} Fallback", ranges, set())


if __name__ == "__main__":
    main()
