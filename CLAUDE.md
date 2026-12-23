# psi-rts

A small 1v1 real-time strategy game in which neither machine ever holds the enemy units its player cannot see:
Private Set Intersection (PSI) decides each turn what each player sees. Read `README.md`, then `docs/plan.md`
(the steps, ticked off as they land), `docs/limits.md` and `docs/speed.md`. The README stays short: detail goes
in `docs/` (`playing.md` for how to run and play things, `limits.md` for every limit).

```bash
cargo test                                   # every check, about half a minute
cargo test -p split -- --ignored             # a whole game as two halves against the full game, half a minute
cargo test -p play --no-default-features     # UI tests without the window or network
cargo clippy --all-targets -- -D warnings
cargo fmt
cargo run --release -p psi --bin psi-bench   # how long an exchange takes, by set size
cargo run --release -p sim --bin play -- quarry 0 2   # two scripted players (styles 0 and 2) play a whole game
cargo run --release -p split --bin split-play -- wide tiles 0 3   # the same as two halves: time and bytes
match_dir=$(mktemp -d)  # a fresh directory for this match
cargo run --release -p split --bin split-play -- crossing blocks --cheat peek --save "$match_dir"   # a hacked client
cargo run --release -p split --bin audit -- "$match_dir"   # and the audit that names it (cheats: see split-play)
cargo run --release -p play                  # the game in a window, against the scripted player (needs a screen)
cargo run --release -p play -- quarry --self --after 200 --picture /tmp/p.png   # a picture of a match, no window
cargo run --release -p play -- --host 7777   # wait for another machine; it runs: play -- --join ADDRESS:7777
cargo run --release -p judge -- serve 7800 --keep /tmp/results.txt   # a judge; players add --judge ADDRESS:7800 --key FILE
cargo run --release -p judge -- report 127.0.0.1:7800 "$match_dir"   # hands it a saved match; `table` prints its table
cargo build --release -p capi                # libpsi_rts.a, the audit for a C or C++ judge (crates/capi/include/psi_rts.h)
cmake -S chain -B chain/build && cmake --build chain/build -j && chain/build/psirts_tests   # the chain processor's C++ tests (chain/README.md)
PYTHON chain/devnet/test.py                  # the processor on a local chain (needs chain/setup.sh; PYTHON is the bridge's, see chain/README.md)
PYTHON chain/devnet/play.py                  # whole games on it, every move written by chain-moves (crates/chain); two minutes
cargo run --release -p play -- --replay "$match_dir"   # a saved match again, fog lifted (--watchers / --watch: live)
cargo build --release --target wasm32-unknown-unknown -p psi --example wasm_bench && node tools/bench/wasm.mjs
tools/web/build.sh && node web/showcase/check.mjs   # the browser page (web/showcase), played in a real browser
python3 tools/figures/figures.py             # draws docs/figures again (--check: fails if they are stale)
```

- **Self-contained.** This repository is meant to be made public; the author's other game engines, their shared
  core and their setting packs are private. Never depend on them, never copy their code, art, names or data
  here, and never name or link them. Small general pieces (integer maths, a seeded generator, a state hash) are written fresh for this game.
- **The `psi` crate matches the C++ library byte for byte** (`EdwardAThomson/Private-Set-Intersection`).
  `crates/psi/tests/vectors.rs` proves it against `tests/vectors/cpp.txt`; `tools/vectors/README.md` says how
  that file is written. A change to a hash, a context string or the order of anything is a change to the
  protocol: say so, and change the C++ library too.
- **No secret is chosen inside `psi`.** The caller derives every secret from the player's master key
  (`psi::derive`), so a referee can recompute every byte later. Never use a secret for two exchanges.
- **The game's rules are deterministic**, as in the engines: integer maths, no clock, no outside randomness, no
  iteration over `HashMap`/`HashSet` in anything that feeds the state. The audit replays a game and must get the
  same bytes.
- **A side knows only what it is shown.** `sim::side::Side` is one player's whole state. It learns of the other
  side only through `begin_turn` (shots) and `observe` (a sight test); nothing else may reach it, and
  `tests/games.rs` checks its bytes do not change with what the other side does out of sight.
- **A half is a side and messages.** `split::Half` holds one side, the player's master key and nothing else of
  the other player. Whatever crosses between halves is bytes in `split::wire`, one reading and one writing per
  message, and every message of a kind is the same length whatever is in it (but for the public list of shots).
  The split game must stay the full game: `crates/split/tests/split.rs` compares them byte for byte each turn.
- **Match files.** `split::save` writes the desktop and scripted match files. Use a fresh directory for each game.
- **The audit is the honest machines again.** `split::audit` replays both `Half`s from the revealed master keys
  and orders and compares each message's hash with the signed one. So anything a `Half` sends must follow from
  its side, its master key and what it was sent, and from nothing else: no clock, no randomness, no thread
  order. A new message or field needs its cheat in `split::Hack` and a test in `tests/audit.rs` that it is
  caught. The signing key is never derived from the master key.
- **A dispute needs one entry, and the earliest false one wins.** `split::audit::dispute` rules from what both
  players show and single `audit::Claim`s, with no record, for a judge that cannot be handed megabytes
  (`docs/xaya.md`). It must give the verdict `audit` gives when handed the first false entry. After a cheat's
  first lie the honest machine's own messages differ from the replay, so a ruling may never rest on a false
  claim while an earlier one is among those handed in.
- **The C library adds no rule.** `crates/capi` reads the game's own files and calls `split::audit`; a verdict
  is a `psi_rts_verdict`, and what cannot be ruled on is a negative number with a reason. The header
  (`include/psi_rts.h`) is written by hand: change it with the functions, and `tests/link.cpp` with both. No
  panic may cross into the caller.
- **The chain's processor adds no rule of the game.** `chain/` (C++, outside Cargo) keeps stakes and time limits
  and asks the game everything else through `chain/rules.hpp`'s `Game`, which `LibGame` answers from
  `libpsi_rts.a`. Whatever it decides must follow from the moves, their order and the block's height, or nodes
  disagree. `crates/chain` writes a player's moves and decides nothing: the processor checks all of it again.
  A change to a move's shape is a change in `chain/moves.hpp`, `crates/chain` and both devnet tests together.
- **A judge is handed signatures, not trust.** `judge::Judge` takes a `split::audit::Report` from anyone, so
  whatever counts against a player must be signed by that player: each message for its match, turn and kind
  (`sign::Entry`), and what it shows afterwards (`audit::Shown`). The judge refuses a report that is not sound
  before it holds anything, rules with `split::audit` and nothing of its own, and has no clock or socket in
  its rules (`judge::serve` has both). A new way to mislead it comes with a test in `crates/judge/tests`.
- **A connection adds waiting and nothing else.** `net::Match` sends the bytes a `split::Seat` makes, one to a
  frame, and keeps the record in `split::Duel`'s order, so two machines play the same bytes as two seats in one
  program (`crates/net/tests/net.rs` checks it). Whatever arrives is from a stranger: lengths and kinds are
  checked before memory is set aside, and every wait has the match's limit. Keys for a real match come from
  `net::random_keys`, never from a phrase or the clock.
- **A replay and a watcher are still one side.** `play::replay` runs the full game from both players' shown
  orders and hands the window a seat's `Side`, as it was or shown every tile through `observe`; a watcher is
  sent a player's `Side` bytes and reads them with `Side::decode`, which trusts none of it. Neither adds a way
  to draw what a side does not hold.
- **The window draws one side.** `play::look` is given the person's own `Side` and nothing else, so the picture
  cannot show what that half was not shown. `play::ui` turns clicks into orders with no window, and `play::canvas`
  is a plain buffer of pixels: both are tested without a screen, and `--picture` writes a PNG. The art is drawn
  in code (`play::ground` paints the map once, `play::sprites` draws each kind with `play::paint`'s pen): there
  are no picture files, and nothing in it is the game's state. The window itself
  (`winit`, `softbuffer`) is only in `main.rs`; try it with `xvfb-run` where there is no screen.
- **The page is the wire.** In `web/showcase` each player is a worker holding one `split::Seat` (`crates/web`,
  plain exported functions, no binding tools), and the page only carries their bytes across and shows them. The
  page never reads a machine's memory, and a worker is sent nothing but what the other machine's messages hold.
  `play` without its `window` feature is what a browser can build: no sockets, no window. The page's referee is
  a third worker that is sent what crossed the wire and, at the end, what both players show; it runs
  `split::audit` and nothing of its own. The memory search looks for `sim::side::Sighting::image`, which is why
  `Sighting`, `Cell` and `Kind` have a fixed layout (`repr`); a test in `crates/web` holds the two together.
- **Figures are drawn, not edited.** `docs/figures` comes from `tools/figures/figures.py` and the numbers at its
  top, which are `docs/speed.md`'s. Measure again, change the number there and in `docs/speed.md`, and draw again.
- **Neither seat is better.** Maps are the same turned half round, and every tie (a path, a free tile, a nearest
  field) is broken in a side's own reading order (`Side::reading`), so a game with the seats changed is the same
  game. Keep new rules that way; `tests/games.rs` checks it.
- **Third-party crates** only where they clearly pay: the curve, the hashes, signatures, randomness for keys
  (`getrandom`, in `net`), and the window (`winit` and `softbuffer`, in `play` only). The game's rules have none.
- **Tests prove it.** A new rule comes with a test; a cheat the audit should catch comes with a test that it does.
- Run only the tests for what you change while working; the push hook (`.githooks/pre-push`, on once
  `git config core.hooksPath .githooks` is set) runs format, clippy and the tests.
- Reports end with Verified and Not verified lists.
