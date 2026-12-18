# UmaHelper

A standalone Windows app that keeps track of an Umamusume account from screenshots.
It never clicks, types in or otherwise touches the game.

- Race page: each stat shows what she has against the recommended amount for that course and running style, and a button fills the minimums with it.

## Now

The **Import** page asks you to import the card and Uma lists from the game's `master.mdb` (read only)
the first time and after game updates, then to download any missing pictures.
The badges, letters and card events are fetched without asking. Both are also under
**Settings**.

Then drop or paste a screenshot.

- **Uma list** is read automatically: who each Uma is, her stars, potential and whether you own her.
  Check the result and save. Only fully visible tiles are read, so scroll and add more screenshots to
  cover the list. Recognition needs the pictures to have been downloaded first.
- **Support Card List** is read too: which card, limit break and level. Every card listed is marked
  as yours. Level digits 2, 6, 7, 8 and 9 aren't taken from real screenshots yet, so check those.
- Umas can be searched by track, distance and style aptitude.
- **My Umas** shows every Uma in the game (from `master.mdb`), yours in colour and first. Sort by stars,
  potential or name, filter by stars and potential, search by name, or click one to correct her by hand.
- **My cards** lists every support card. Mark the ones you own and set their limit break and level.
  Click a card to see its picture, boosts, skills and training events, double-click to mark it as owned.
  The size of the cards in the list is set in **Settings**.
  Search by skill or boost names, and sort by rarity, level, name, how many skills or boosts a card
  has, or how much of one boost (unique bonuses counted, at your level or the maximum).
  **Can level up** shows the owned cards below their level cap.
- Clicking an Uma also shows her aptitudes and lists her unique skill, starting skills and what each
  potential level unlocks, with the skills
  those can evolve into and what that takes. Hover a skill's name to read what it does.
- **Deck** ranks your cards for one race: pick an Uma and a track, distance and style, and skills the
  game would never activate there are left out, as are those asking for a place in the field the style
  seldom holds. Every skill is labelled with what it is limited to. Picking a **Race** (so far
  CM23 Pisces Cup 2) also checks each skill against its season, weather, ground, direction, corners
  and slopes. Click six cards to see their boosts together (Race
  Bonus against the suggested 34%) and the skills they can give. One card you do not own can be added
  as borrowed, at full limit break. As in the game, no Uma can appear twice (group cards count everyone on them), and none of the
  trainee herself. Up to ten decks can be saved for each Uma, in the **Saved** tab.
- **Team** plans a Team Trials team of three per race (Sprint, Mile, Medium, Long, Dirt). The left
  side lists every Uma of your Stable with a button per race (greyed when she isn't A in both); a
  character already in the team can't be picked again, in any outfit, and full races stop being offered.
- **Stable** keeps your own trained Umas: pick who she is, drop or paste her screenshots (several if needed), then tag her (Parent, Team Trials, Race, or your own), and fill in stats and skills. The stats and aptitudes are shown as the game shows them, with their letters. Skills are grouped as unique (with a level), character-specific, inherited uniques and general; hover a name for its text. Screenshots of the game's Umamusume Details screen are read automatically: stats, aptitudes and the skill list (scroll and send more screenshots to get them all). Reading numbers and skill names needs [Tesseract](https://github.com/UB-Mannheim/tesseract/wiki) installed on Windows. The Umas page is now called **Uma Bank**. The **Inspiration** tab is read too: each spark (blue stat, pink aptitude, green unique skill, white skill/race) with its 1–3 stars, for the Uma herself and for each parent, who is told from her unique skill.
- **Race** (simulator, first step) picks a racecourse, surface, course and conditions from the game's database and draws a 2D map: phases, slopes, corners and straights, with a hover cursor. Pick an **Entrant** from your Stable to see whether her aptitudes are A or better for the course, how her stats compare with minimums you set, and how many of her skills (with unique skills' levels) can activate there. The corners and slopes of each course aren't in the game's database, so the program downloads them once from the community course data of [uma-tools](https://github.com/alpha123/uma-tools) (GPL-3; not shipped with the program) into `course_data.json`, which covers nearly every course; the hand-entered Champions Meeting layout is the fallback.
- **Train**, at the bottom of the sidebar, counts down the 50 minutes of an independent training and
  has Windows ring an alarm at the end, even if the app is closed. **Settings** can test the alarm.
- Other screens are saved with the type you choose.

Card pictures, Uma portraits, rarity badges, type icons and grade letters are downloaded from
[umamusu.wiki](https://umamusu.wiki), once each. They are Cygames' art and are not part of this repository.
What event choices give comes from the same wiki (CC BY-SA); skills and event titles come from your
`master.mdb`.

Data and downloaded pictures stay on your PC, under `%APPDATA%\UmaHelper\data`
(**Settings**, **Open picture folder**). Pictures built into the app are in [`assets/textures`](assets/textures), the font in [`assets/fonts`](assets/fonts).

The reader was made from 16:10 PC screenshots of the Global version.

## Planned

- Read the career result, Team Trials composition and pull results
  (image matching, with Tesseract for text).
- Track runs, rewards and what changed after a pull.
- Suggest the next step using fixed rules.

## Get the app

Open the latest run under **Actions** and download `UmaHelper-windows`.

To build it yourself: `cargo build --release`.

Every skill now also keeps its numbers from the game's database (effects such as target speed, acceleration or recovery with their values, durations, cooldowns, activation conditions, evaluation points, skill point cost, group and tags), shown under its description when you hover it. They are saved in `skills.json`, and the program re-imports the game's lists by itself the first time it finds them missing.

Each skill also gets a rough **worth in metres** (`src/skill_score.rs`, method and guesses in `docs/SKILLS.md`): target speed and instant speed times how long it lasts in a race of that length (cut short by the finish, from where its conditions say it fires), acceleration for its first few seconds, and a share of recovery. It shows when you hover a skill, and the Deck page can sort cards, and the deck's skills, by it.
