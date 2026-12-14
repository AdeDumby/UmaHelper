Pictures that are built into the app. Replace a file with one of the same name
and rebuild to change how it looks.

| File | Shown as |
| --- | --- |
| `lb_full.png`, `lb_empty.png` | Limit break diamonds on a card |
| `star_full.png`, `star_empty.png` | Stars under an Uma |
| `nav_import.png`, `nav_umas.png`, `nav_cards.png`, `nav_settings.png` | Sidebar icons (white, see-through background) |

To add one, put the file here and add a line for it in `src/textures.rs`.
Card pictures, Uma portraits, rarity badges and type icons are not here: the app
downloads them to your PC.
