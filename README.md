# UmaHelper

A standalone Windows app that keeps track of an Umamusume account from screenshots.
It never clicks, types in or otherwise touches the game.

## Now

Drop or paste a screenshot.

- **Uma list** is read automatically: who each Uma is, her stars, potential and whether you own her.
  Check the result and save. Only fully visible tiles are read, so scroll and add more screenshots to
  cover the list. Recognition needs the portraits to have been imported and downloaded first.
- **Support Card List** is read too: which card, limit break and level. Every card listed is marked
  as yours. Level digits 2, 6, 7, 8 and 9 aren't taken from real screenshots yet, so check those.
- Umas can be searched by track, distance and style aptitude (import from the game again if your
  list was made by an earlier version).
- **My Umas** shows every Uma in the game (from `master.mdb`), yours in colour and first. Sort by stars,
  potential or name, filter by stars and potential, search by name, or click one to correct her by hand.
- **My cards** lists every support card, imported from the game's own `master.mdb`
  (read only; import again after game updates). Mark the ones you own and set their limit break and level.
  Click a card to see its picture and boosts, double-click to mark it as owned.
- Other screens are saved with the type you choose.

Card pictures, Uma portraits, rarity badges and type icons are downloaded from
[umamusu.wiki](https://umamusu.wiki), once each. They are Cygames' art and are not part of this repository.

Data and downloaded pictures stay on your PC, under `%APPDATA%\UmaHelper\data`
(**Open picture folder** in the app). Pictures built into the app are in [`assets/textures`](assets/textures), the font in [`assets/fonts`](assets/fonts).

The reader was made from 16:10 PC screenshots of the Global version.

## Planned

- Read the career result, Team Trials composition and pull results
  (image matching, with Tesseract for text).
- Track runs, rewards and what changed after a pull.
- Suggest the next step using fixed rules.

## Get the app

Open the latest run under **Actions** and download `UmaHelper-windows`.

To build it yourself: `cargo build --release`.
