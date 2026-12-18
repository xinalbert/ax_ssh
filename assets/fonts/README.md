# Bundled Application And Terminal Fonts

AxSSH distributes these independently licensed fonts with the application.
They are not Slint imports. The four JetBrains Mono faces are compiled into the
executable as the always-available application and Terminal default. The other
families are read from this directory on a blocking worker. All font bytes are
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
| JetBrains Mono | Regular, Bold, Italic, Bold Italic | `LICENSE-JetBrainsMono.txt`, `AUTHORS-JetBrainsMono.txt` |
| Monaspace Neon Var | Variable | `LICENSE-Monaspace.txt` |

Release packages must retain `assets/fonts/` next to the executable, or under
the platform resources path resolved by `src/app/font_bridge.rs`. Maple Mono NF
CN, Iosevka Term, and AxSSH Nerd Font Fallback provide the bundled Han and
symbol coverage. Monaspace Neon is an optional primary family. All license
notices must stay with the package.

The fallback is a renamed subset of the Nerd Fonts v3.5.1 Symbols Nerd Font
Mono Regular face. It contains the 231 catalog code points missing from the
coverage shared by the bundled Maple Mono NF CN Regular and Bold faces.
To regenerate it, use FontTools 4.69.1 and the upstream
[`glyphnames.json`](https://raw.githubusercontent.com/ryanoasis/nerd-fonts/v3.5.1/glyphnames.json)
and [`NerdFontsSymbolsOnly.zip`](https://github.com/ryanoasis/nerd-fonts/releases/download/v3.5.1/NerdFontsSymbolsOnly.zip):

```sh
python3 scripts/subset_nerd_font.py glyphnames.json NerdFontsSymbolsOnly.zip
```
