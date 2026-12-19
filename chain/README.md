# chain

A game state processor for psi-rts on the Xaya framework: a program that reads the game's moves from a chain,
keeps the table of matches and points, and rules a dispute by running the game's own audit.
[PLAN.md](PLAN.md) says what it does, in which steps it was built and what is left;
[docs/xaya.md](../docs/xaya.md) says why. It runs on a local chain. It has not been on a public one.

What is here so far is the rules: it reads moves, keeps the tables, pays a match both players agree on, and
rules a dispute with the game's own Rust code. `psirtsd` is the daemon that puts those rules on the framework; `devnet/test.py` runs it on a local chain. It needs no chain and none of the framework, but it does need Rust: the build makes `libpsi_rts.a` with Cargo.

```bash
sudo apt-get install -y cmake pkg-config libjsoncpp-dev libsqlite3-dev libgtest-dev
cmake -S chain -B chain/build && cmake --build chain/build -j
chain/build/psirts_tests
```

| File | What it is |
| --- | --- |
| `moves.hpp` | The six moves (host, join, result, dispute, show, claim) and `ParseMove`, which refuses anything not exactly one of them |
| `base64.hpp` | Bytes inside a move's JSON: one spelling for each run of bytes, nothing else read |
| `schema.hpp` | The tables: names and their points, matches, the claims handed in during a dispute |
| `rules.hpp` | The rules: hosting, joining, the result both players say, disputes, the time limits, points |
| `lib_game.hpp` | The game's own answers from `libpsi_rts.a`: do two greetings make a match, is this signed, how is the dispute ruled |
| `tests/data` | Files of real matches for the tests, written and kept current by `crates/capi/tests/chain_files.rs` |
| `blocks.hpp` | A block as the framework hands it over, put to the rules; and the whole state as JSON for a client |
| `logic.hpp`, `main.cpp` | `psirtsd`, the daemon: the framework's class and flags, with no rule in them. Built only where `libxayagame` is installed |
| `setup.sh` | Builds the framework itself (about ten minutes), for the later steps |

This folder is C++ and is not part of the Cargo workspace, so `cargo test` and the push hook do not run its
tests: run them by hand as above.

With the framework installed (`chain/setup.sh`) the same build makes the daemon:

```bash
chain/build/psirtsd --xaya_rpc_url=http://localhost:8000 --game_rpc_port=8600 --datadir=/tmp/psirts
```

It then answers `getcurrentstate` on its port with the names and matches (`blocks.hpp` says in what shape).

## On a local chain

`devnet/test.py` starts a local EVM chain (anvil), the Xaya X bridge and `psirtsd`, and plays the moves of
real matches through them: a match both players agree on, then one with a hacked client that is disputed and
ruled a fraud, the cheat's stake going to the other player. It takes a few seconds. It needs the framework
(`setup.sh`) and is run with the bridge's own Python, which has the libraries it uses:

```bash
SRC/xayax/.venv/bin/python3 chain/devnet/test.py   # setup.sh prints this path when it is done
```

`devnet/play.py` does the same with whole games and no prepared bytes. Two scripted players play a game to its
end off the chain, and every move is written by the game's own tool, `chain-moves` (`crates/chain`), from what
a player's machine saved: an honest game whose loser stays silent is disputed and paid from the processor's
replay, and in a game with a hacked client the other player's machine reads what the cheat showed from the
chain, finds its first false message and holds up that one entry. It takes about two minutes, and needs
`cargo build --release -p split -p chain` first.

```bash
cargo run --release -p chain --bin chain-moves -- /tmp/match host 30      # the move that hosts the saved match
cargo run --release -p chain --bin chain-moves -- /tmp/match next 0 1     # audit it for seat 0: a result, or a claim
```

Nothing here has been on a public chain or a testnet.
