# Playing, watching and the browser page

The game in a window:

```bash
cargo run --release -p play                            # against the scripted player
match_dir=$(mktemp -d)  # a fresh directory for this match
cargo run --release -p play -- wide tiles --save "$match_dir"   # another map, exact sight, and keep the record
cargo run --release -p play -- --host 7777 quarry      # wait for another person, on this map
cargo run --release -p play -- --join 192.0.2.7:7777   # join the match hosted at that address
cargo run --release -p play -- --replay "$match_dir"     # a saved match again, with the fog lifted
```

The maps are `crossing`, `quarry`, `lakes` and `wide`. `tiles` tests sight tile by tile and `blocks` on 2 by 2
blocks, which is cheaper and a little coarser ([limits](limits.md)).

Use a fresh directory for each `--save`. Both the desktop game and `split-play` refuse to overwrite
an existing match or a partial save. An empty directory is fine. After a write error the saver tries to remove its own files.
A crash can leave a partial save. Keep it separate and use a fresh directory for the next game.

## Controls

Left click selects a unit or building, and dragging selects every unit in the box. Right click sends the selected
units: to a place, at an enemy, or (harvesters, on a field) to harvest. The buttons on the right build and train;
a building's button then wants a click where it is to stand, and a right click on a button takes the last one
back. `X` stops, `Esc` cancels, the arrows or WASD scroll, and a click on the small map moves the view. Destroy
every enemy building to win.

The panel's last lines say all that this machine holds of the enemy: the units in sight now and the buildings
seen before. There is nothing else to find in its memory.

## Two machines

One player hosts (`--host PORT`, with the map and `tiles` or `blocks`), the other joins (`--join ADDRESS:PORT`)
and plays what the host offers. The connection is a plain one from the joiner to the host, so the host's port
must be reachable: the same network, or a forwarded port. Nothing in it is secret but what the protocol hides,
and every message is signed.

Each turn has ten seconds by default (`--limit SECONDS` on the host, from 1 to 600). That covers all sends,
replies and local work between them. Either machine can cause a timeout, so it ends play without a win.
A lost connection ends play the same way: this machine cannot know why the other went. When a match is played out, each machine shows the other its key and orders and audits the whole
match, which takes some seconds; the result is under the outcome. `--save DIRECTORY` keeps the record for the
`audit` command, and `--judge` reports the match to [a judge](#a-judge).

## A judge

A judge is a third machine that matches are reported to, for a ladder or a tournament. It audits each match
itself and keeps a table. [What it can and cannot do](enforcement.md#the-judge-as-built).

```bash
cargo run --release -p judge -- serve 7800 --keep results.txt     # the judge
cargo run --release -p play -- --host 7777 --judge JUDGE:7800 --key me.key      # one player
cargo run --release -p play -- --join HOST:7777 --judge JUDGE:7800 --key me.key # the other, on its machine
cargo run --release -p judge -- table JUDGE:7800                  # the table
```

`--key FILE` is the player's name on the table: a signing key made the first time and kept in that file.
Whoever has the file is that player. Without it every match is played under a new name. When the match is over,
however it ended, each machine sends the judge the record, its own key and orders, and the other player's if
it showed them. A player whose key never arrives is ruled not to have shown it after the judge's `--wait`
(60 seconds unless set).

With `--keep`, use a single judge per log. If saving fails, the judge prints the error and refuses reports
and table requests until it can write again. Fix the storage problem and retry while the judge is running.
Pending rulings live in memory. An incomplete final line is ignored on restart and discarded on the next write.

A saved match can be handed in too, by anyone:

```bash
match_dir=$(mktemp -d)  # a fresh directory for this match
cargo run --release -p split --bin split-play -- crossing blocks --cheat peek --at 300 --match one --save "$match_dir"
cargo run --release -p judge -- report JUDGE:7800 "$match_dir"
```

## Replays and watching

`--replay DIRECTORY` plays a saved match again (`--from SECONDS` starts part way in). It needs what both
players showed after the match, so it is the whole game: Space pauses, `1` and `2` sit at either seat, `F`
lets the fog fall to show what that player saw or lifts it again, and `+` and `-` change the speed.

Replay checks the keys against the match greetings and checks any signed copies of the orders that
accompany the save. Older saves without those signatures still load. Run `audit` to verify the play itself.

During a match, `--watchers PORT` lets other machines look on with `--watch ADDRESS:PORT`. A watcher sees one
player's own view, because that is all that player's machine has to show. Nobody can watch both sides of a
match that is still being played, the players included; that is the point of the thing.

## In a browser

`web/showcase/` is a page that plays a match between two machines and shows everything that crosses between
them. Each player is a worker with its own memory, running the same `split::Seat` as the desktop game, and
draws its own picture from its own side. The page between them is the wire: it carries their messages across
and lists each one with its size and first bytes. Either side can be played by hand.

A third worker is the referee. It is sent each message as it crosses and keeps a hash and a signature of each.
When the match ends, or at "Stop and audit", both players show their keys and orders and the referee plays both
machines again. "Player 2's client" makes that machine any of the seven hacked clients, from that turn: the one
that looks at player 1's base does see it, on its own picture, and the audit then names it and the turn.

"Search this machine's memory" under each view does what a map hack does: the page takes every byte of that
machine's memory and looks for each unit and building the other player has, laid out as the program holds a
thing it has been shown (`Sighting::image`). At the start of a match it finds none of them. Later it finds
the ones that machine was shown and not the rest; in one scripted match at turn 800, 13 of 19. It is a
demonstration on this program as built, not a proof about every client.

```bash
rustup target add wasm32-unknown-unknown
tools/web/build.sh                             # builds web/showcase/showcase.wasm
python3 -m http.server 8000 -d web/showcase    # then http://localhost:8000/
node web/showcase/check.mjs                    # plays it in a real browser (needs Playwright)
```

The two machines here are in one tab, so this shows the protocol; it is not a way to play someone else. A
browser has one thread a worker, so sight is tested on 2 by 2 blocks by default ([speed](speed.md)).

## Without a window

```bash
cargo run --release -p sim --bin play -- quarry                   # two scripted players; --map prints the map
cargo run --release -p split --bin split-play -- quarry tiles     # the same as two machines, with what it costs
cargo run --release -p play -- quarry --self --after 200 --picture /tmp/p.png   # a picture of a match

# The second player's client is hacked from turn 300; then the audit of the saved record:
match_dir=$(mktemp -d)  # a fresh directory for this match
cargo run --release -p split --bin split-play -- crossing blocks --cheat peek --at 300 --save "$match_dir"
cargo run --release -p split --bin audit -- "$match_dir"
```

The cheats are `peek`, `hide`, `decoy`, `phantom`, `shrug`, `mint` and `deny`: looking beyond sight, hiding
units, a false packet, a shot from nowhere, ignoring damage, free money and never admitting defeat.
