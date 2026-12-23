# The plan

A small, complete 1v1 RTS in which neither machine ever holds the enemy units its player cannot see. It is a
showcase first: something to play, record and write about.

## Decided (1 December 2026)

- Rust. The `psi` crate is a port of the C++ library and gives the same bytes.
- Self-contained: no dependency on the author's private game engines, and nothing copied from them.
- A real game: economy, base, several unit kinds, played to a finish. Not one unit against one unit.
- Shots are public, signed events. Firing reveals the shooter anyway.
- The owner of a unit does not learn that it was seen (tag plus sealed packet, below).
- The C++ library is changed only by pull requests its author reviews.
- Spectators: a full replay after the game, or one side's view live. Never a live view of everything.
- Open: the licence, before the repository is made public.

## The game

| Part | In the game |
| --- | --- |
| Economy | One resource in fields; harvester and refinery |
| Buildings | Headquarters, power plant, barracks, factory, gun turret |
| Units | Scout, infantry, tank, artillery (splash damage), harvester |
| World | Three or four tile maps, about 64 by 64; shroud and fog; ghosts of buildings seen before |
| Winning | Destroy every enemy building |
| Opponent | Another person over the network, or a simple scripted opponent on the same machine |

Left out on purpose: campaign, aircraft, ships, research, packs, mods, more than two players, a strong computer
opponent. Combat has no dice: damage is a fixed number per weapon and armour, so the two machines have no shared
random number to agree on.

## Split state

Each machine runs only its own side. What it knows of the enemy is a fresh snapshot, each sight test, of whatever
stands in its sight. Each turn (a few ticks, 200 ms) a machine:

1. Runs its own side: its orders, plus the public events the other side sent last turn (shots).
2. Publishes a salted hash of its whole private state, which commits it to that state without showing it.
3. As the seer, works out its sight cells (terrain is public) and sends them blinded.
4. As the owner, lists every cell that holds something of its own: a unit, a building tile, or ground it has
   changed. For each it sends a tag and a sealed packet of what is there.
5. Gets its blinded cells back transformed, matches them against the other side's tags, and opens the packets that
   match. Those are the enemy things it sees.
6. Signs everything it sent. The signed messages of both sides, in order, are the transcript.

The key that makes a tag also opens its packet, so the owner never learns which of its units were seen. Packets
are a fixed size, both sets are padded to a fixed count with dummies derived from the player's key, and tags are
sent sorted by their own bytes, so nothing leaks from sizes or order.

A seen unit is not handed over to be simulated by both sides. The seer gets a new snapshot at the next test if the
unit is still in sight. So each machine's game is a function of two things only: its own orders and the signed
messages it received.

## Hard cases

| Case | Rule |
| --- | --- |
| Shooting | A shot is a public, signed event: shooter, weapon, target cell. The target's machine applies the damage. |
| Splash | The shot names its impact cell and radius. The victim's machine damages everything of its own in the radius, seen or not. The shooter learns of a hit only if it sees the unit. |
| Shared resource | Harvesting is "ground I have changed": the harvester's owner keeps how much it took from each cell, and those cells are in its set. When the other side looks at the cell, the packet says how much is gone. |
| Blocking | Enemy units do not block each other. Buildings do, and a building is always seen before it is reached. |
| Placing buildings | Only on cells in your own sight. |
| Remembered buildings | The seer keeps a ghost of each building it has seen. Local memory, no protocol. |
| Winning | The loser's machine announces that its last building is gone. A machine that refuses is caught by the audit. |
| Leaving or stalling | The match stops with no winner: neither machine can know why the other went quiet ([limits](limits.md)). |

## Cheating and the audit

Before the game each player commits to a secret master key, in a signed greeting that also names its public
signing key, the map and the settings. Every secret of every turn is derived from the master key (`psi::derive`).
Every message is signed, over a hash of both greetings, so a message from one match proves nothing in another.
After the game each player reveals its master key and its list of orders. Anyone holding the transcript can then
run both sides in full and recompute every byte each machine should have sent. The verdict is one of: honest,
fraud at a named turn and message, or bad signature.

The signing key is a second secret and is never revealed: were it derived from the master key, anyone could forge
a transcript once the master key was out. The transcript holds only a hash and a signature per message, since the
audit works each message out again; a four-minute game's record is under half a megabyte, where the messages
themselves were tens of megabytes. Up to the first message that differs, both replayed machines have been fed
exactly what honest play feeds them, so that message's signer is the one who was not playing honestly, and the
honest player is never blamed. A player who reveals other orders than it played, or another key, is caught the
same way.

| Cheat | Caught because |
| --- | --- |
| Asking about cells you cannot see | The replay gives your true sight cells; your blinded cells do not match |
| Leaving your units out of your set | The replay gives your true cells; your tags do not match |
| A shot from a unit that is not there, or out of range | The replay has no such shooter |
| Ignoring damage, free money, illegal orders | Your state hash for that turn does not match the replay |
| Sending a false packet | The packet is recomputed from your true state |

Limits, to be said plainly wherever this is shown: this is deterrence, since a prober has the answer before being
caught, so a result only counts once the audit passes. Telling a friend what you see is outside any cryptography.
Being shot at tells you a shooter exists. Testing sight on blocks shows a hacked client up to a tile beyond its
true sight, in a match that uses blocks (`docs/speed.md`).

No chain is needed. The audit is an offline tool; a chain, a tournament server or the two players themselves can
each be the judge that reads its verdict.

## Steps

- [x] 1. `psi` crate: tag mode, seed derivation and padding, matching the C++ library's test vectors. Speed
      measured, native and WebAssembly (`docs/speed.md`).
- [x] 2. Sealed packets in `psi`, sorted by tag; the work shared among cores and measured again. The block size
      is a setting of a match; the padded sizes wait for real sight counts from step 3.
- [x] 3. The game's rules (`crates/sim`): map, economy, buildings, units, combat and fog, played in full by tests
      with no network and no PSI. Each side is already its own state that learns of the other only through shots
      and sight tests. Two scripted players finish a game on each of the four maps in about four minutes of game
      time. Sight counts from those games are in `docs/speed.md`.
- [x] 4. Split state in one program (`crates/split`): two halves that talk only through messages. The key test:
      at every test, what each half sees equals what the full game says it should see, and nothing more; and
      each half's side stays the full game's side byte for byte through whole games. The cost of a whole game,
      in time and bytes, is in `docs/speed.md`. Left for later steps: signatures and the audit (5), the loser
      saying it has lost and time limits (7), and what a match does when a side outgrows its room.
- [x] 5. Transcript, commitments, signatures and the audit tool (`split::sign`, `split::audit`, the `audit`
      command). One test per cheat in the table above, played by a hacked client (`split::Hack`) against an
      honest one. The record keeps a hash and a signature for each message, 96 bytes, not the message. The
      loser's turn message says it has lost.
- [x] 6. The player (`crates/play`, the `psi-rts` command): window, art drawn in code (terrain, units that turn, shadows, soft fog, bursts), side panel, and the scripted
      opponent, playable alone. The match behind the window is two halves with signed messages and PSI between
      them, and the window draws from the person's half only. The picture is drawn by the processor into a
      buffer of pixels, so tests and pictures need no window. Not yet played by a person when this was ticked.
- [x] 7. Two machines over the network (`crates/net`; `psi-rts --host PORT` and `--join ADDRESS:PORT`). The
      same signed messages, one to a frame, over a plain connection; both machines keep the same record. Keys
      come from the machine's source of randomness. Each turn has a shared deadline (10 seconds by
      default). A timeout or a lost connection stops play without a win, since the record
      cannot prove who caused either. When a match is played out each machine shows the other its key and
      orders and runs the audit there and then. Tried between two programs on one machine, not yet between two
      computers. Still to settle: a player who will not show its key (now: the match is marked not audited),
      and a side that outgrows its room (now: the match stops).
- [x] 8. Replay with the fog lifted; watching one side live. `psi-rts --replay DIRECTORY` plays a saved match
      again from both players' orders (`play::replay`): from either seat, as that player saw it or with the fog
      lifted, paused or up to eight times as fast. `--watchers PORT` on a player's machine and `--watch
      ADDRESS:PORT` on another show that player's half as it is played (`net::Watchers`): what that player sees
      and no more, since that is all the machine holds. `Side::decode` reads a side back from its bytes. A
      delayed view of everything for broadcasts is still for later.
- [x] 9. Browser showcase page (`web/showcase`, `crates/web`): both players' views side by side, each in a
      worker of its own, with the bytes on the wire between them. A third worker is a referee that audits the
      match at its end or when asked, and player 2's client can be made a hacked one to see it named. Either
      machine's whole memory can be searched for the other player's units, as a map hack would: it finds those
      the machine was shown and no others.
- [x] 10. Figures and diagrams for the blog and vlog (`docs/figures`, drawn by `tools/figures/figures.py` from
      the measured numbers); the limits set out in full (`docs/limits.md`).

- [x] 11. A judge for a ladder or a tournament (`crates/judge`; `psi-rts --judge ADDRESS:PORT --key FILE`).
      Machines report their matches to it; it audits them itself and keeps a table by player. For that a record
      had to be safe in a third party's hands: each message is now signed for its turn and kind as well as its
      match, and what a player shows afterwards is signed. A player who does not show its key is named after a
      wait. This settles step 7's open question as far as it can be settled. `docs/enforcement.md` has what a
      judge cannot do.

All the steps are done. What has not been done: a person playing a whole match, two real computers, and any
outside review.

Later and optional: a delayed view of everything for broadcasts, a chain as judge, more than two players, and
split state in the main game.
