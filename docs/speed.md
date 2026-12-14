# What an exchange costs

Measured 1 December 2026 with `psi-bench` (native) and `tools/bench/wasm.mjs` (WebAssembly in Node 22), on one
core of a cloud machine (Intel Xeon, 2.1 GHz). A desktop will be faster; treat these as the slow end.

## Per element

Every piece of work is one multiplication on the curve per element, plus hashing.

| Work | Who | Per element, native | Per element, WebAssembly |
| --- | --- | --- | --- |
| Tags | sender, per own element | 42 µs | 112 µs |
| Blind | receiver, per own element | 42 µs | 114 µs |
| Answer | sender, per receiver element | 38 µs | 105 µs |
| Finish | receiver, per own element | 38 µs | 106 µs |

WebAssembly is about 2.7 times slower. curve25519-dalek's 64-bit arithmetic, forced on in WebAssembly
(`--cfg curve25519_dalek_bits="64"`), was slower still, about twice the default, so the default stays.

## Per sight test, on one core

In the game each machine is the receiver for its own sight cells (`V` of them) and the sender for the cells that
hold its own things (`S`), and both sets are padded to fixed sizes. One sight test, both directions, costs each
machine `V` blinds, `V` finishes, `V` answers (to the other's cells) and `S` tags:

| `V` (sight cells) | `S` (own cells) | Native, one core | WebAssembly, one core | Sent per test |
| --- | --- | --- | --- | --- |
| 2048 | 128 | 248 ms | 680 ms | 135 KB |
| 1024 | 128 | 127 ms | 347 ms | 70 KB |
| 512 | 128 | 66 ms | 181 ms | 37 KB |
| 256 | 128 | 36 ms | 98 ms | 20 KB |
| 128 | 128 | 21 ms | 56 ms | 12 KB |

These rows are worked out from the per-element costs above, which the benchmark's own rows bear out (a receiver
of 2048 measured 162 ms for blind and finish, and a sender 76 ms to answer it). "Sent" is 32 bytes for each tag,
blinded point and transformed point a machine sends, without packets.

## Several cores, and the sealed form

Step 2 added the sealed packets (a 32-byte payload here) and shares the per-element work among the machine's
cores. Sealing and opening cost almost nothing beside the curve: the per-element times above still hold. On the
same cloud machine, which has four cores, with `S` = 128, each machine's cost for one sight test in both
directions (seal, blind, answer and open) was:

| `V` (sight cells) | One core | Four cores | WebAssembly (one thread) | Sent per test |
| --- | --- | --- | --- | --- |
| 2048 | 255 ms | 73 ms | about 730 ms (not run) | 141 KB |
| 1024 | 132 ms | 44 ms | 381 ms | 76 KB |
| 512 | 71 ms | 23 ms | 201 ms | 43 KB |
| 256 | 38 ms | 13 ms | 109 ms | 27 KB |
| 128 | 22 ms | 13 ms | 63 ms | 18 KB |

Four cores give a little over three times the speed once there is enough work to share.

## What it means

A turn is 200 ms. On one core, testing sight tile by tile does not fit: a late-game army with a couple of thousand
tiles in sight would spend more than a whole turn on it. Three things bring it in, and they multiply:

1. **Use the other cores** on the desktop (done, above). With four, even 2048 tiles is 73 ms.
2. **Test every second turn** (400 ms). Units cross a tile more slowly than that.
3. **Test sight on blocks, not tiles.** With 2 by 2 blocks, a sight of 2048 tiles is about 512 blocks. The cost:
   a hacked client could learn of a unit up to one tile beyond its true sight, since the packet for a block is
   opened when any tile of the block is in sight. An honest client still draws only what is truly in sight.

So the desktop can afford exact, tile-by-tile sight with a test every second turn, which is the stronger claim
for a showcase: a hacked client sees nothing it should not. The browser, with one thread, cannot, and needs blocks
or small armies. The block size is therefore a setting of a match (1 for tiles, 2 for 2 by 2 blocks) and not a
constant, and the padded sizes `V` and `S` are settled against real sight counts once the game's rules exist
(step 3).

### Counts from whole games (step 3)

Twelve games between the scripted players on the four maps (`cargo run --release -p sim --bin play`), each about
2,300 to 2,950 ticks:

| Per side, at its largest | Tiles |
| --- | --- |
| In sight (`V`) | 567 to 857 |
| With something of its own on them (`S`): units, building tiles, ore taken | 56 to 75 |

So `V` = 1024 and `S` = 128 hold these games on tiles: about 3,200 curve operations a test for each machine, or
roughly 130 ms on one core and 35 to 40 ms on four, by the figures above. Scripted games are short and their
armies small; a long game between people will see more, so 2048 stays the size to plan for until step 6 gives
counts from real play. A match that outgrows its sizes has to fall back to blocks, not send a bigger set, since a
set that grows says how much is in it.

### Whole games as two halves (step 4)

`cargo run --release -p split --bin split-play -- wide tiles 0 3` plays a scripted game as two halves and checks
it against the full game every turn. Four cores, a sight test every second turn (0.4 s):

| Map, sight on | Room (seen, held) | Each machine's work for a test | Each machine sends |
| --- | --- | --- | --- |
| `crossing`, tiles | 1024, 128 | 48 ms on average, 80 ms at worst | 186 kB a second |
| `crossing`, 2 by 2 blocks | 320, 96 | 17 ms on average, 66 ms at worst | 83 kB a second |
| `wide`, tiles | 1024, 128 | 44 ms on average, 141 ms at worst | 186 kB a second |
| `wide`, 2 by 2 blocks | 320, 96 | 16 ms on average, 41 ms at worst | 83 kB a second |

The worst figures are single slow tests on a shared cloud machine, not a trend. So exact sight fits a desktop's
0.4 s with room to spare. The bytes are the cost to watch: 186 kB a second each way is about 1.5 megabits, fine
on broadband and too much for a poor link. An ask is 32 bytes a seen tile and is sent whole every test; nearly
all the rest is the same points coming back multiplied. Blocks more than halve it. The turn messages (state
hashes and shots) are under 1 kB a second.

### The audit (step 5)

Signing adds 64 bytes to a message and no time worth counting. The audit does both machines' work again, so it
takes about as long as the sight tests of the match did on one machine, twice over: 20 s for a 233 s game on 2
by 2 blocks, four cores. A cheat is found as soon as the replay reaches it. The record of that game is 451 kB
(4,664 messages at 96 bytes), and what each player reveals afterwards is 6 kB.

The library's coarse-to-fine cascade does not help once sets are padded: its saving comes from the fine level
being small when little matches, and a fine level padded to a fixed size costs the same every time. Unpadded, its
size would tell the owner roughly how much of its army is being watched.

### In a browser (step 9)

The showcase page (`web/showcase`) runs each player in its own worker, in WebAssembly on one thread each. On 2
by 2 blocks, in Chromium on the same cloud machine, a sight test took 120 to 210 ms a machine (asking, answering
and opening together), against the 400 ms between tests. A whole scripted game on the crossing map, 1,135 turns
and 3 minutes 47 seconds of game time, played in 123 s with nothing held back, 1.85 times real speed, and each
machine sent 19 MB (84 kB a second). So blocks keep a browser ahead of the game with about half its time spare;
exact tiles do not fit one thread, as the figures above said they would not.

The page's referee, a third worker, audited 151 turns of an honest match in 20 s, a little longer than they took
to play (14 s), since it does both machines' work on one thread. A client hacked at turn 20 was named in 3 s.

## One thing found on the way

The C++ library sent a padded set's tags in the order of the sorted elements, and the dummies (`D:...`) sort
before every real cell (`L...`). So the place of a matched tag told the receiver how many elements sort before
it; matching the sender's first real element gave the number of dummies exactly, which is the set size the
padding was there to hide. The fix costs nothing: send the tags sorted by their own bytes. The sealed form here
always did (`Sender::start_sealed`), and since December 2026 the plain form does too, here and in the C++
library. `the_place_of_a_tag_does_not_give_the_set_size_away` in `crates/psi/tests/exchange.rs` holds it.
