# UmaHelper

A standalone Windows app that keeps track of an Umamusume account from screenshots.
It never clicks, types in or otherwise touches the game.

## Now

Drop or paste a screenshot.

- **Uma list** is read automatically: stars, potential and whether you own each Uma.
  Check the result, type each new Uma's name once, and save. She is recognised by her portrait
  after that. Only fully visible tiles are read, so scroll and add more screenshots to cover the list.
- **My Umas** can be filtered by stars and potential.
- Other screens are saved with the type you choose.

Data stays on your PC, under `%APPDATA%\UmaHelper\data`.

The reader was made from 16:10 PC screenshots of the Global version.

## Planned

- Read the card list, career result, Team Trials composition and pull results
  (image matching, with Tesseract for text).
- Track runs, rewards and what changed after a pull.
- Suggest the next step using fixed rules.

## Get the app

Open the latest run under **Actions** and download `UmaHelper-windows`.

To build it yourself: `cargo build --release`.
