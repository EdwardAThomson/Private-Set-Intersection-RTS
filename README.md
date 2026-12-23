# PSI-RTS: peer-to-peer fog of war

A small 1v1 real-time strategy game. Each machine runs its own side. The two machines use Private Set
Intersection (PSI) to work out what each player can see, with no server in the middle.

The desktop game defaults to **2×2 blocks** for speed. At the edge of sight, a machine can learn about units
up to one tile beyond what the player sees. Choose **exact tiles** to limit each honest sight test to the
visible tiles. A client that lies about its sight can learn more during play. The [post-match audit](#a-player-who-lies)
checks these requests once both players reveal their keys and orders. See [the scripted cheats](docs/playing.md#without-a-window)
and [the limits](docs/limits.md).

![A match from one player's seat](docs/screenshots/game.jpg)

*One player's view. The panel counts the enemy units and buildings the simulation remembers.*

## What this is, and why

This repository is a working demonstration of one idea: that fog of war can be enforced by cryptography
instead of by trust. It holds a complete small game (economy, base building, five kinds of unit, four maps), a
Rust port of the PSI protocol, the audit that catches a cheating client, and a browser page that shows all of
it happening.

It exists because map hacks are an old problem. Most RTS games have both machines run the whole game, so each
holds every enemy unit and only the drawing code hides them. A hacked client simply draws them. Anti-cheat
software tries to spot the hack, and a trusted server can hold the game instead, at the price of running one.
Here, each player's machine receives only the enemy information revealed by the sight tests and gameplay,
such as the position of a unit that fires a shot.

Map hacks are a known problem in big competitive games, Age of Empires II among them, and the cryptographic
answer has been studied before. [docs/background.md](docs/background.md) has the context and the earlier work.

It is built to be read, shown and written about: a showcase of the technique on a real game, with its costs
measured and its limits stated. It is not a finished game, and not yet something to run a ladder on.

![What each machine holds](docs/figures/holds.svg)

## How it works

Every second turn, the two machines use PSI to match the places one player can see with the places where
the other has something. The owner learns nothing about which places the other player looked at.

In `tiles` mode each place is one tile. In `blocks` mode, seeing any tile in a 2×2 block lets the machine
open records for the whole block. The game discards records outside the player's actual sight.

The protocol is Edward Thomson's, from his C++ library
[Private-Set-Intersection](https://github.com/EdwardAThomson/Private-Set-Intersection); `crates/psi` is a Rust
port that gives the same bytes.

![One sight turn](docs/figures/sight-turn.svg)

## A player who lies

The sight test trusts each machine to tell the truth about its own sets, and a hacked client need not. It can
ask about tiles it cannot see, leave its own units out of its answers, or invent a unit, a shot or money.

Nothing stops such a lie as it is told. It is caught afterwards:

1. Before the match each player commits to a secret master key. Every secret of every turn comes from it.
2. Every message is signed, and every turn each machine signs a hash of its whole state.
3. When the match ends both players show their keys and orders. Anyone can then play both machines again and
   compare every message with the one that was signed.

The first message an honest machine would not have sent is named, with its player and its turn. Seven kinds of
lying client are played in the tests, and each is caught.

So this is deterrence and not prevention. A client that looks beyond its sight does see what it asked for,
until the audit; a result should count only once the audit has passed. A player who refuses to show its key
cannot be audited at all, and what follows from that is for whoever runs the matches.

Who that could be (the players themselves, a tournament server, a referee holding keys, a blockchain holding
deposits) and what it would take to stop a lie as it is told are set out in
[docs/enforcement.md](docs/enforcement.md). The first two are built: each machine audits its own match, and
there is a small anti-cheat server, called the judge. Machines send it their finished matches; it plays each one
again for itself, names anyone who cheated, and keeps a table for a ladder or a tournament.

![How a cheat is found](docs/figures/audit.svg)

## Status

Early, and a showcase more than a game. What works:

- Whole matches between two machines that share nothing but signed messages, in one program, over a network
  connection, and in a browser.
- A window to play in, against a scripted player or another person, with replays and live watching of one side.
- The audit, which names each of seven kinds of hacked client in the tests.
- An anti-cheat server for a ladder or a tournament, called the judge: machines report their finished matches
  to it, it audits them, names anyone who cheated and keeps a table.
- A browser page that shows both machines, every message between them, a hacked client being caught, and a
  search of a machine's memory for the other player's units.

![The browser page](docs/screenshots/browser-page.jpg)

*The browser page: each player's machine, every message between them, and a search of player 2's whole memory
for player 1's units. It finds the 13 that machine was shown and none of the other 6.*

What has not happened: no person has played a whole match, two machines have only been two programs on one
computer, and nobody outside has reviewed the cryptography or the code.

## Try it

Rust comes from `rust-toolchain.toml`. The window needs a screen.

```bash
cargo run --release -p play          # play the scripted player on 2×2 blocks
cargo run --release -p play -- tiles # play with exact sight tests
cargo test                           # every check, about half a minute

# The browser page: both machines side by side, and the messages between them
rustup target add wasm32-unknown-unknown
tools/web/build.sh
python3 -m http.server 8000 -d web/showcase    # then http://localhost:8000/

# A match with a hacked client, and the audit that names it
match_dir=$(mktemp -d)  # a fresh directory for this match
cargo run --release -p split --bin split-play -- crossing blocks --cheat peek --at 300 --save "$match_dir"
cargo run --release -p split --bin audit -- "$match_dir"
```

[docs/playing.md](docs/playing.md) has the controls, playing another person, a judge for a ladder, replays,
watching, and the browser page.

## What it protects, and what it does not

- **It stops** reading hidden units out of memory or off the wire. They are not in memory, and what crosses is
  blinded, sealed and always the same length.
- **It catches afterwards, and does not stop,** a client that lies inside the protocol
  ([above](#a-player-who-lies)).
- **It does not touch** telling a friend what you see, scripts that play for you, or a player who refuses to
  show its key.
- **It is small**: two players, small maps, some dozens of units, and about 1.5 megabits a second each way.

[docs/limits.md](docs/limits.md) is the full list, and should be read before any claim is made for this.

## What is where

| Where | What |
| --- | --- |
| `crates/psi` | The protocol: tags, sealed packets, and every secret derived from one master key |
| `crates/sim` | The game's rules, one side at a time. No dependencies |
| `crates/split` | One machine's half of a match, its messages, signing, the record and the audit |
| `crates/net` | The same messages between two machines |
| `crates/judge` | A judge that is sent matches, audits them and keeps a table |
| `crates/capi` | The audit and the dispute check as a C library, for a judge in another language |
| `crates/chain` | A player's saved match as the moves a chain's processor takes (`chain-moves`) |
| `chain/` | That processor, in C++ on the Xaya framework: stakes in points, disputes ruled by the audit. Runs on a local chain |
| `crates/play` | The window: one side drawn, mouse and keys, replays |
| `crates/web`, `web/showcase` | The browser page |
| `tools` | Test vectors from the C++ library, the WebAssembly benchmark, the figures, the page's build |

| Document | What |
| --- | --- |
| [docs/background.md](docs/background.md) | Why map hacks are possible, what has been tried, and earlier work |
| [docs/plan.md](docs/plan.md) | The design in full, and the steps it was built in |
| [docs/limits.md](docs/limits.md) | What it protects and what it does not |
| [docs/enforcement.md](docs/enforcement.md) | Who can judge a cheat, a blockchain as judge, and what prevention would take |
| [docs/xaya.md](docs/xaya.md) | Stakes and disputes on a chain through the Xaya framework: the design, built in `chain/` and run on a local chain |
| [docs/speed.md](docs/speed.md) | What a sight test costs in time and bytes |
| [docs/playing.md](docs/playing.md) | Playing, two machines, replays, watching, the browser page |
| [docs/figures](docs/figures/README.md) | Drawings and charts, light and dark, for writing and talking about this |

## Author and related work

By [Edward Thomson](https://github.com/EdwardAThomson) of [Octonion Software](https://octonion.io), who makes
games as [Octonion Games](https://octonion-games.itch.io).

- [Private-Set-Intersection](https://github.com/EdwardAThomson/Private-Set-Intersection): the C++ library whose
  protocol this game uses. `crates/psi` matches it byte for byte.
- [Preventing cheaters in Fog Of War Games](https://edward-thomson.medium.com/preventing-cheaters-in-fog-of-war-games-69f202fbe107):
  the 2020 post the design comes from.
- [docs/background.md](docs/background.md): earlier work by others on the same problem.

## Licence

Copyright (c) 2026 Edward Thomson.

This program is free software under the [GNU Affero General Public License, version 3](LICENSE). You may use,
study, change and share it. If you pass it on, or run a changed version as a service that others reach over a
network, you must offer its source under the same licence. It comes with no warranty.

For use on other terms, such as inside a closed product, a commercial licence can be had from
[Octonion Software](https://octonion.io). Contributions are by arrangement, so that this stays possible.

The third-party crates it builds on keep their own licences.
