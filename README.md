# UmaHelper

A standalone Windows app that keeps track of an Umamusume account from screenshots.
It never clicks, types in or otherwise touches the game.

## Now

Drop or paste a screenshot, choose what it shows, and save it.
The log stays on your PC, under `%APPDATA%\UmaHelper\data`.

## Planned

- Recognise the screen type by image matching.
- Read the Uma list, card list, career result, Team Trials composition and pull results
  (image matching, with Tesseract for text).
- Track runs, rewards and what changed after a pull.
- Suggest the next step using fixed rules.

## Get the app

Open the latest run under **Actions** and download `UmaHelper-windows`.

To build it yourself: `cargo build --release`.
