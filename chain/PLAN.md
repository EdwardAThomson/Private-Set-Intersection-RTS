# The game state processor: a plan

What `docs/xaya.md` calls step 3: a program that follows a chain through the Xaya framework and holds matches,
stakes and disputes for this game. This is the plan for it, written after reading the framework's code and
building it. Its seven steps are done and ticked below; "What is left" at the end says what they do not cover.

## What was found out first

- **The framework builds here, and a devnet runs.** On Ubuntu 24.04 (GCC 13, CMake 3.28) the pinned stack
  builds in about ten minutes: `libxayagame` 1.0.3, the Xaya X bridge, and Foundry's local chain. With it the
  author's xaya-roguelike builds and its devnet smoke test passes (a local EVM chain, the bridge, the
  processor, moves sent and state read back). `setup.sh` is that build. So the processor can be written and
  tested end to end on one machine, with no public chain.
- **A processor is a plain program.** It is a C++ class on `xaya::SQLiteGame`: for each block it is handed the
  moves as JSON and changes an SQLite database, and the framework undoes a block on a reorganisation. No
  contract is written, and nothing is metered. Calling `libpsi_rts.a` from it is an ordinary function call.
- **A true game channel does not fit, and is not needed.** The channel framework's boards have one player to
  move at a time (`BoardRules::WhoseTurn`). Here both move at once, five turns a second. The roguelike's
  multiplayer does not use channels either: it settles by moves that the processor replays. This plan does the
  same.
- **A move is text.** On an EVM chain the accounts contract takes a move as printable ASCII with no length
  limit of its own; gas is the limit. Bytes go as base64 inside JSON. What a player shows for a four-minute
  game is 6 kB, 8 kB as base64, which is affordable; an hour's game would be about 120 kB and wants a more
  compact form for orders first.
- **Upstream has moved on.** The pin is `libxayagame` at April 2026; its `master` is 136 commits ahead, mostly
  fixes. The bridge is pinned before a change to its build. Build on the pins the roguelike is tested against,
  and move them as a task of its own.

## Where it lives

Here, in `chain/`: the processor in C++ with CMake, its tests, and the devnet scripts in Python. It changes
together with `crates/capi`, and one repository is one thing to keep in step. Cargo does not see this folder,
so the game builds and tests as before on a machine with none of the framework. The push hook stays as it is;
the processor's tests are run by hand (`chain/README.md` will say how), since they need the framework.

`libxayagame` is MIT-licensed, which this repository's AGPL can link.

## The moves

All under one game id. A match is named by its id (`psi_rts_match_id`), which both greetings give.

| Move | From | Holds | The processor |
| --- | --- | --- | --- |
| `host` | first player | its greeting, a stake | opens a match and holds the stake; the greeting names the map by its hash |
| `join` | second player | the match's number, its greeting, the same stake | checks both greetings are for one of the game's maps and one set of settings; the match is on, and the block is noted |
| `result` | each player | the match, the turns played, who lost | when both say the same, pays out; nothing is replayed |
| `dispute` | either | the match | opens a dispute; from here both must show |
| `show` | each player | what it shows (`audit::Shown`), base64 | checks it is signed by that player for this match, and keeps it |
| `claim` | either | claims (`audit::Claim`, 102 bytes each), base64 | checks each is signed for its place, and keeps it |

Time limits are counted in blocks, and each is a constant of the rules:

- a hosted match nobody joins is closed and the stake returned;
- a match with no agreed result by its limit can be disputed by either player, or is void if neither does;
- in a dispute, a player who has not shown by the limit loses its stake to the other;
- when the time for claims ends, the processor calls `psi_rts_dispute` once and rules: fraud loses the stake,
  a wrong key loses the stake, an honest game is paid as it stands, and a game nobody had lost is void.

As built (`rules.hpp`): a hosted match is closed after `JOIN_BLOCKS` (1800). A match being played has no limit
of its own; the count starts when a player first says how it ended, and the other then has `RESULT_BLOCKS` (900)
to say the same or either to dispute, which is also the grace a player who dropped out has to come back. A
player says a result once. Both saying nobody lost is void at once. A pair of greetings is one match and never
a second, or the first one's signatures would hold in it.

A dispute, as built: either player may dispute a match being played, and from then it is over as a game. Each
has `SHOW_BLOCKS` (900) to show; one who has not loses its stake to the one who has, and if neither has the
match is void. Once both have shown, either has `CLAIM_BLOCKS` (900) to hold up entries, since a player can
only find the other's false message after seeing what the other shows. Then `psi_rts_dispute` is called once.
What is shown and each claim is checked for its signature as it comes (`psi_rts_shown_signed`,
`psi_rts_claim_signed`), so the ruling is never handed bytes nobody signed. A player who disputes a game still
being played gets a void match at best: it must show too, and a game nobody had lost is void.

**Stakes are points to begin with.** This game has no currency. Each name starts with a number of points in
the processor's table and stakes those; the table is the ladder. Staking a chain's own coin means payments to
an address the game controls, and is left for later.

## What the C library still needs

The processor is handed greetings, not a record. `crates/capi` gets one more function, `psi_rts_case`: build the
bare record (map, settings, both greetings) from two greetings, refusing greetings that do not agree or are for
no map of the game's. A greeting holds its map's hash, so the map is found among the game's four by that.

## Steps

- [x] 1. `psi_rts_case` in `crates/capi` (above), with its tests and its line in the C++ link test.
- [x] 2. The schema and the move parser: every move read and refused or taken, with unit tests that need no
  framework (SQLite and JSON only), as the roguelike's are.
- [x] 3. The rules: host, join, result, the time limits, and points paid. Unit tests for each path.
- [x] 4. The dispute: show, claim, the ruling through `libpsi_rts.a`. Unit tests with files of real matches,
  written by a small Rust tool: an honest match, each kind of cheat, a player who does not show.
- [x] 5. The daemon on `libxayagame`, and state as JSON for a client to read.
- [x] 6. A devnet test in Python: two names host and join, a result is agreed; then a cheat is disputed and
  loses its stake, on a local chain.
- [x] 7. The game's side: the player's program writes its moves as files (greeting, result, what it shows, a
  claim for the first false entry it finds), and a script sends them. Sending from the window itself, with a
  wallet, is later work.

Rough size: 1,500 lines of C++, as many again of tests, 500 of Python, 400 of Rust. Seven pull requests, one a
step.

## Decided

1. **A player who stops.** Such a match is void and both stakes go back, and the table counts unfinished
   matches against both names so that a habit shows. There is a window of grace first: a match is not void
   until its limit in blocks has passed, so a player whose connection drops has that long to come back and
   finish, and an agreed result posted inside it stands. Coming back needs the game itself to take up a match
   again after a connection is lost, which it cannot do yet: that is a piece of the game's side (step 7), not
   of the processor. A rule that makes the silent player lose is left for later.
2. **No limit on a match's length.** This is a demonstration, and a limit could not be kept to anyway. The
   cost is known: a dispute replays the match once inside the processing of a block, about 20 s for a
   four-minute game on four cores, and longer for a longer game.
3. **Stakes are points.** The game id is `psirts`, and a name starts with 100 points.

## What is left

The seven steps are done, on a local chain. What they leave:

- **A public chain.** Nothing here has been on a testnet. A chain reorganisation has not been tried.
- **The window does not send moves.** `chain-moves` writes them from a saved match and a script sends them. A
  player in the window would need a wallet, and to post its greeting before it plays: today the greetings are
  read from the record afterwards. The bytes are the same; the order of doing things is not yet the real one.
- **Coming back after a lost connection.** The processor gives the grace; the game cannot yet take a match up
  again (decision 1 above).
- **Long games.** What a player shows is 5.6 kB after a four-minute game and grows with the orders given. The
  processor replays a disputed game inside one block: about 20 s for that game here.
- **A player who goes quiet.** A stopped match is void (decision 1), so a player who is losing can stall and
  keep its stake. `docs/xaya.md`, "A player who goes quiet", has the design for a rule that does better: the
  next message called for on the chain, and a clock for each player.
- **A match nobody ever reports** stays open with its stakes held.
- The limits in blocks are guesses, and the state is served whole with no paging.
