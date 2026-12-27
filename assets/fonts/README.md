# Bundled Application And Terminal Fonts

AxSSH distributes these independently licensed fonts with the application.
In the Slint build, the four JetBrains Mono faces are compiled into the
executable as the always-available application and Terminal default. Other Slint
font families are read from this directory on a blocking worker. Font bytes are
registered through the application `FontRegistry` on the Slint UI thread. The
selected Terminal family remains primary. Maple Mono NF CN leads the `Hani`
fallback list, and Iosevka Term leads the Common-script list. AxSSH Nerd Font
Fallback follows those two families in both lists. Both Settings font lists
present the selectable bundled families before discovered system monospace
fonts. The exact terminal shortcut glyphs `⌃` and `⌘` are a
separate coverage policy: selected family first, then native/discovered system
candidates, with registered bundled families last. They retain the configured
font size; this does not guarantee their ink fits a narrower terminal cell.

| Family | Files | License |
| --- | --- | --- |
| Maple Mono NF CN | Regular, Bold | `LICENSE-MapleMono.txt` |
| Iosevka Term | Regular, Bold, Italic, Bold Italic | `LICENSE-Iosevka.txt` |
| AxSSH Nerd Font Fallback | Regular, terminal fallback only | `LICENSE-NerdFontFallback.txt` |
| AxSSH Hangul Fallback | Regular, egui fallback from Noto Sans KR | `LICENSE-NotoSansKR.txt` |
| AxSSH Terminal Symbols | Regular, egui fallback from JuliaMono | `LICENSE-JuliaMono.txt` |
| AxSSH Han Fallback | Regular, egui fallback from Noto Sans Mono CJK SC | `LICENSE-NotoCJK.txt` |
| AxSSH Noto script and music subsets | Regular, egui terminal fallbacks | `LICENSE-NotoScripts.txt` |
| Noto Emoji | Variable, monochrome egui terminal fallback | `LICENSE-NotoEmoji.txt` |
| Noto Color Emoji | CBDT/CBLC bitmap font embedded in the egui executable | `LICENSE-NotoColorEmoji.txt` |
| JetBrains Mono | Regular, Bold, Italic, Bold Italic | `LICENSE-JetBrainsMono.txt`, `AUTHORS-JetBrainsMono.txt` |
| Inter | Variable, egui interface at weights 400 and 600 | `LICENSE-Inter.txt` |
| Monaspace Neon Var | Variable | `LICENSE-Monaspace.txt` |

The egui interface embeds the unmodified
[InterVariable.ttf](https://rsms.me/inter/font-files/InterVariable.ttf), version
`4.001` from [revision 9221beed3](https://github.com/rsms/inter/commit/9221beed3e5b521ce94050ca542f568755c17c22).
Its SHA-256 is `4989b125924991b90d05b2d16e0e388c48f7d5bb8b30539bbf9c755278d0ccaf`.
The interface also uses the bundled script fallbacks for localized labels.

Release packages must retain `assets/fonts/` next to the executable, or under
the platform resources path resolved by `src/app/font_bridge.rs`. Maple Mono NF
CN, Iosevka Term, and AxSSH Nerd Font Fallback provide the bundled Han and
symbol coverage. Monaspace Neon is an optional primary family. All license
notices must stay with the package.

AxSSH Hangul Fallback is the renamed regular-weight subset of Noto Sans KR
from the Google Fonts repository at revision `b38c5c93af322c45f633e17ac440ec1e6c94d489`,
under `ofl/notosanskr/`. FontTools 4.69.1 instantiates weight 400 and
subsets Hangul code points in `U+1100–11FF`, `U+3130–318F`,
`U+A960–A97F`, and `U+AC00–D7FF`. The egui font stack includes this face
so Korean text is usable on systems without a Korean font installed.

The fallback is a renamed subset of the Nerd Fonts v3.5.1 Symbols Nerd Font
Mono Regular face. It contains the 231 catalog code points missing from the
coverage shared by the bundled Maple Mono NF CN Regular and Bold faces.
To regenerate it, use FontTools 4.69.1 and the upstream
[`glyphnames.json`](https://raw.githubusercontent.com/ryanoasis/nerd-fonts/v3.5.1/glyphnames.json)
and [`NerdFontsSymbolsOnly.zip`](https://github.com/ryanoasis/nerd-fonts/releases/download/v3.5.1/NerdFontsSymbolsOnly.zip):

```sh
python3 scripts/subset_nerd_font.py glyphnames.json NerdFontsSymbolsOnly.zip
```

## egui terminal fallbacks

The egui preview embeds its font files at build time. Its terminal starts
with JetBrains Mono and the JuliaMono subset. Maple Mono NF CN, the Hangul
and Nerd Font subsets, and the Noto fallbacks provide further script and
symbol coverage. Noto Color Emoji supplies color bitmaps for supported
sequences such as `👩‍💻`. The monochrome path uses Noto Emoji outlines.

| Bundled file | Pinned source |
| --- | --- |
| `AxSSH-TerminalSymbols-Regular.ttf` | [JuliaMono-Regular.ttf, v0.63.2](https://github.com/cormullion/juliamono/blob/v0.63.2/JuliaMono-Regular.ttf) |
| `AxSSH-HanFallback-Regular.otf` | [NotoSansMonoCJKsc-Regular.otf, Sans2.004](https://github.com/notofonts/noto-cjk/blob/Sans2.004/Sans/Mono/NotoSansMonoCJKsc-Regular.otf) |
| `AxSSH-{Sans…,SerifTibetan,Music}Fallback-Regular.ttf` | [Static Noto faces at ffebf8c](https://github.com/notofonts/noto-fonts/tree/ffebf8c1ee449e544955a7e813c54f9b73848eac) |
| `NotoEmoji-Variable.ttf` | Unmodified [Noto Emoji 3.002 from Google Fonts](https://github.com/google/fonts/tree/8b0a1d0f5983c89bc2b93f1b5fb55f9e252744b5/ofl/notoemoji) |
| [`NotoColorEmoji.ttf`](../egui/NotoColorEmoji.ttf) | Unmodified [Noto Color Emoji v2.051](https://github.com/googlefonts/noto-emoji/blob/8998f5dd683424a73e2314a8c1f1e359c19e8742/fonts/NotoColorEmoji.ttf) |

Noto Color Emoji SHA-256 is `72a635cb3d2f3524c51620cdde406b217204e8a6a06c6a096ff8ed4b5fd6e27b`.

Rebuild the renamed subsets with FontTools 4.69.1 and the pinned originals.
Copy the `Noto<face>-Regular.ttf` files listed in the script into one
directory. Use the sources under `hinted/ttf` for the script and music
faces and `unhinted/ttf` for Noto Serif Tibetan. The generator retains the
original copyright and license records and the OpenType layout features.

```sh
python3 scripts/subset_egui_terminal_fonts.py JuliaMono-Regular.ttf NotoSansMonoCJKsc-Regular.otf --noto-source-dir noto-sources
```
