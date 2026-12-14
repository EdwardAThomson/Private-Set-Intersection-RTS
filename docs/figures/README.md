# Figures

Drawn by `python3 tools/figures/figures.py`; never edit them by hand. Each has a light form (`name.svg`) and a
dark one (`name-dark.svg`). The numbers are the measured ones in `docs/speed.md`, set out at the top of the
script with where each came from. `python3 tools/figures/figures.py --check` fails if these files are not what
the script draws.

| Figure | What it shows |
| --- | --- |
| `holds.svg` | What each machine holds in an ordinary RTS and in this game. The whole idea in one picture |
| `sight-turn.svg` | The three messages of a sight turn, each way, with their sizes on 2 by 2 blocks |
| `exchange.svg` | The arithmetic for one tile: blind, multiply, unblind, and the tag and sealed packet |
| `audit.svg` | How a cheat is found: commitment, signed messages, the record, the reveal and the replay |
| `test-time.svg` | Each machine's work for one sight test, desktop and browser, against the 400 ms between tests |
| `by-tiles.svg` | One sight test by how many tiles are in sight: one core, four cores, a browser thread |
| `bytes.svg` | What each machine sends a second, and what a whole game's bytes were made of |

Pictures of the game itself are made by the game, with no window (the two in `docs/screenshots` were made
this way):

```bash
cargo run --release -p play -- quarry --self --after 200 --picture /tmp/match.png   # one player's view
tools/web/build.sh && node web/showcase/check.mjs /tmp/page.png    # the browser page, and /tmp/page-hacked.png
```

The second writes the page after an honest audit, and again with player 2's client hacked and named.
