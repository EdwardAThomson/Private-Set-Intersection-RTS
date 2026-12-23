# What it protects, and what it does not

This is the full list. It should be said plainly wherever the game is shown.

![What each machine holds](figures/holds.svg)

**What it stops.**

- **Reading the whole enemy army out of memory.** Each machine runs only its own side. During play, sight
  tests and shots reveal enemy information. The block mode described below can reveal more than the window draws.
- **Reading them off the wire.** What a machine asks about is blinded, what it is told is sealed, and every
  message of a kind is the same length whatever is in it.
- **A forged or borrowed record.** Every message is signed for its match (both players' greetings), its turn
  and its kind, so it proves nothing in any other match or anywhere else in the record.

**What it catches afterwards, and does not stop.** A client that lies inside the protocol gets what it lied
for until the match ends. One that asks about tiles it cannot see does see them. Then both players show their
keys and orders, the match is played again, and the first message an honest machine would not have sent is
named, with its player and turn. Asking beyond sight, hiding units, false packets, shots from nowhere, ignored
damage, free money and refusing to admit defeat are each played by a hacked client in the tests and caught. So
this is deterrence: a result should count only once the audit has passed, and whoever keeps the ladder has to
act on the verdict.

**What it does not do.**

- **A player who will not show its key** cannot be audited. Between two players the match is marked not
  audited. A judge, if the match is reported to one, names the player whose key did not come
  ([enforcement](enforcement.md#the-judge-as-built)), which is a mark on a table and not a proof of cheating.
  A timeout or a lost connection stops play without awarding a win. The record cannot prove who caused
  either: a player who is losing can go quiet, and a player can be knocked off the network by someone who
  knows its address, which the other player does. So a stalled match is nobody's, and the judge's mark
  against the player whose key did not come may fall on one who was cut off. What would settle it is a
  clock that both players share ([a chain](xaya.md#a-player-who-goes-quiet)), which is not built.
- **A judge keeps a table and no more.** A new key is a new name, two players who agree can trade wins, and a
  ban or a forfeit is for whoever runs the ladder.
- **Telling a friend what you see**, a second account, or watching the other player's stream. No cryptography
  touches these.
- **What play itself gives away.** A shot names the unit that fired it and where it stood, so being shot at
  shows you the shooter. The list of shots in a turn message is as long as the shots fired. Ore that has been
  taken from a field you can see says someone was there.
- **Sight on blocks is coarser than sight.** In a match that tests 2 by 2 blocks, a hacked client can learn of
  a unit up to one tile beyond its true sight. An honest client still draws only what is in sight. Exact tiles
  have no such gap and cost more than twice as much ([speed](speed.md)).
- **Help with playing**: scripts that click faster or aim better than a person. This is about what a client
  knows, not what it does with it.
- **Your orders stay private only until the match ends.** The audit needs them, so the other player sees your
  whole game afterwards.

**How far it goes.**

- Two players, small maps, armies of some dozens of units. Each side's sets have a fixed room (1,024 tiles in
  sight and 128 held on tiles; 320 and 96 on blocks), and a side that outgrows it stops the match.
- About 1.5 megabits a second each way on exact tiles and 0.7 on blocks, nearly all of it the sight test.
- Sight is tested every 0.4 seconds, not every tick.
- A desktop with four cores has time to spare on exact tiles. A browser has one thread and needs blocks.
- The audit does both machines' work again, so it takes about as long as the match's sight tests did.

**How far it has been tried.** The protocol is checked byte for byte against the C++ library, and the cheats
above are caught in tests. Nobody outside has reviewed the cryptography or this code. It rests on the usual
assumptions for this kind of exchange (the decisional Diffie-Hellman problem on ristretto255, and hashes that
behave as random), which a large quantum computer would break. Whole matches have been played by scripted
players only, and two machines have only been two programs on one computer.
