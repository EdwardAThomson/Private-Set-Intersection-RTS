# The game state processor: a plan

What `docs/xaya.md` calls step 3: a program that follows a chain through the Xaya framework and holds matches,
stakes and disputes for this game. This is the plan for it, written after reading the framework's code and
building it. Nothing in this folder but `setup.sh` is built yet. Steps are ticked off here as they land.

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
| `host` | first player | its greeting, a stake, a map's name | opens a match and holds the stake |
| `join` | second player | the host's name, its greeting, a stake | checks both greetings are for that map and one set of settings; the match is on, and the block is noted |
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

**Stakes are points to begin with.** This game has no currency. Each name starts with a number of points in
the processor's table and stakes those; the table is the ladder. Staking a chain's own coin means payments to
an address the game controls, and is left for later.

## What the C library still needs

The processor is handed greetings, not a record. `crates/capi` gets one more function: build the bare record
(map, settings, both greetings) from two greetings and a map's name, refusing greetings that are not for that
map or do not agree. The maps are the game's four, found by name.

## Steps

- [ ] 1. `psi_rts_case` in `crates/capi` (above), with its tests and its line in the C++ link test.
- [ ] 2. The schema and the move parser: every move read and refused or taken, with unit tests that need no
  framework (SQLite and JSON only), as the roguelike's are.
- [ ] 3. The rules: host, join, result, the time limits, and points paid. Unit tests for each path.
- [ ] 4. The dispute: show, claim, the ruling through `libpsi_rts.a`. Unit tests with files of real matches,
  written by a small Rust tool: an honest match, each kind of cheat, a player who does not show.
- [ ] 5. The daemon on `libxayagame`, and state as JSON for a client to read.
- [ ] 6. A devnet test in Python: two names host and join, a result is agreed; then a cheat is disputed and
  loses its stake, on a local chain.
- [ ] 7. The game's side: the player's program writes its moves as files (greeting, result, what it shows, a
  claim for the first false entry it finds), and a script sends them. Sending from the window itself, with a
  wallet, is later work.

Rough size: 1,500 lines of C++, as many again of tests, 500 of Python, 400 of Rust. Seven pull requests, one a
step.

## To decide before step 3

1. **A player who stops.** A player who is losing can stop sending. The record cannot show who went silent.
   The plan for the first version: such a match is void and both stakes go back, and the table counts
   unfinished matches against both names so that a habit shows. A rule that makes the silent player lose needs
   the match to go on over the chain for a while, which is a design of its own.
2. **How long a dispute may take a node.** A dispute replays the match once: about 20 s for a four-minute game
   on four cores, inside the processing of a block. A limit on a match's length (say fifteen minutes of game
   time for staked matches) keeps that bounded.
3. **The game id and the starting points.** Names only; they are fixed once anything is public.
