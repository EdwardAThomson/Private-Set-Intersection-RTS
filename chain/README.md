# chain

The start of a game state processor for psi-rts on the Xaya framework: a program that reads the game's moves
from a chain and keeps the table of matches and points. [PLAN.md](PLAN.md) says what it will do and in which
steps; [docs/xaya.md](../docs/xaya.md) says why. It is not finished, and nothing here has run on a chain.

What is here so far reads moves, keeps the tables, and plays out a match that both players agree on. Disputes
are not acted on yet. It needs no chain and none of the framework:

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
| `rules.hpp` | The rules that need no replay: hosting, joining, the result both players say, the time limits, points |
| `setup.sh` | Builds the framework itself (about ten minutes), for the later steps |

This folder is C++ and is not part of the Cargo workspace, so `cargo test` and the push hook do not run its
tests: run them by hand as above.
