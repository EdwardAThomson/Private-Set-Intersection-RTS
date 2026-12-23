# psi-rts on Xaya: a chain as the judge

This is the design note. What it sets out has since been built and runs on a local chain, never yet a public
one: the dispute check (`split::audit::dispute`), the C library (`crates/capi`), the processor (`chain/`, whose
`PLAN.md` says what is left) and the tool that writes a player's moves (`crates/chain`). The note is kept as it
was written, so "would" below often means "does". It says how a match of this game could be
staked, settled and disputed on a blockchain through the [Xaya](https://xaya.io) framework, and what would have
to be written. [enforcement.md](enforcement.md) sets out why one would want a judge that nobody runs; this note
is about one way to get it.

## Why Xaya, and not a contract

The hard part of a chain as judge is the verdict. The audit plays a whole match again, and no contract can
afford that, so [enforcement.md](enforcement.md) names two heavy ways round it: a challenge game or a succinct
proof.

Xaya takes a third way. A game on Xaya is not a contract. Players post small *moves* to a chain, and every node
that follows the game runs the same program, the game state processor (GSP), which reads the moves and works out
the state. That program is ordinary native code and is not metered. So it can do what a contract cannot: run
this game's audit, whole, when a move asks it to.

The same author's [xaya-roguelike](https://github.com/EdwardAThomson/xaya-roguelike) already works this way. Its
GSP is C++ on `libxayagame`, it reaches an EVM chain (Polygon) through the Xaya X bridge, its dungeon runs are
played off the chain, and at the end a player posts a log that the GSP plays again before it banks anything. Its
staked duels hold both players' stakes in the game's state and settle them from that replay. The
[PSI library](https://github.com/EdwardAThomson/Private-Set-Intersection)'s `docs/commit_reveal_spec.md` names
this game's case outright: a fast 1v1 game, each pair in a channel, with only commitments and disputes on the
chain.

## What goes on the chain, and what never does

A turn is 200 ms and each one carries a sight test, so a match is thousands of turns and megabytes of messages.
Nothing about a turn is ever posted. The chain sees a match three times at most.

| Move | Who | What it holds | Size |
| --- | --- | --- | --- |
| **Host** | first player | Its greeting (`sign::Hello`: signing key, the master key's hash, settings, map hash) and a stake | 173 bytes and the stake |
| **Join** | second player | Its greeting and a stake. The two greetings give the match its id | the same |
| **Result** | both | Each signs the same line: this match, this many turns, who lost | under 200 bytes each |
| **Dispute** | either, if they do not agree | See below | 6 kB a player, and 102 bytes a claim |

When both post the same result, the GSP pays out and plays nothing again. That is the usual end, and it costs
two small moves. It is the roguelike's mutual-consent settlement, unchanged.

## A dispute

Either player may refuse the result and ask for the audit. Both then have a fixed number of blocks to post what
they show: the master key and orders, signed (`audit::Shown`), about 6 kB each for a four-minute game. A player
who does not show in time loses its stake. That answers the player who will not reveal.

With both shown, every node can play both honest machines again from the start (`split::audit`). What it cannot
have is the record of what was really sent: 451 kB for that same game, too much to post. It does not need all of
it. Each message was signed for its match, turn and kind (`sign::Entry`), so a single entry stands on its own:

1. The accuser posts one signed entry of the other player's with its place (`audit::Claim`): 102 bytes.
2. The GSP plays the match again up to that turn. If the honest machine would have sent a message with another
   hash, the signer is a cheat.

One rule keeps this from being turned on an honest player. After a cheat's first false message, the honest
machine answers what it was sent, so its own later messages differ from the replay too. The cheat could post
one of those. So a claim opens a short window in which the accused may answer with an *earlier* entry of the
accuser's that fails the same check. The earliest false message wins, which is what the audit's verdict already
means: the first message an honest machine would not have sent.

This check is written and tested: `split::audit::dispute` takes the greetings, what both players show and any
number of claims, and never the record. Each of the seven hacked clients in the tests is caught by its one false
entry, with the verdict the whole record gives; an honest player's later entry, held up alone, does blame the
honest player, and the cheat's earlier one puts it right. With no false claim the verdict is how the honest game
stands from the orders shown, so the same call settles who won.

## What it takes to build

1. **The audit behind a C interface.** Done: `crates/capi` builds `libpsi_rts.a`, and `include/psi_rts.h` has
   its four functions (bytes in, a verdict out). `libxayagame` is C++ and this game is Rust, so this is what a
   GSP links; a C++ program in the crate's tests links it and gets the audit's rulings. The audit is integer
   maths and hashes throughout, so every node gets the same answer; its threads change the time it takes and
   not the result.
2. **The claim check.** Done: `split::audit::dispute`, above, and its tests in `crates/split/tests/audit.rs`.
3. **The GSP.** Host, join, result and dispute moves, the stakes, and the time limits in blocks. The roguelike's
   duel code is the model for all of it. Planned in [chain/PLAN.md](../chain/PLAN.md), with the framework's build in
   `chain/setup.sh`.
4. **The client.** The player's program posts the moves and, on a dispute, what it shows. The match itself, the
   connection and the judge crate stay as they are.

## Open points

- **A player who stops.** As built, such a match is void. [A player who goes quiet](#a-player-who-goes-quiet)
  below says why, and sketches the rule that would do better. It is a design, not built.
- **The cost of a replay.** The audit of a four-minute game took 20 s on four cores. Every node pays that for
  every dispute, so a dispute must cost the loser enough to be rare.
- **A true game channel.** `libxayagame`'s channel framework gives closing and disputes for free, but its boards
  are turn by turn with one player to move. This game's players move at once. Whether a turn of this game can be
  cast as a board move is not worked out, and the settlement above does not need it.
- **Which key signs.** A match's signing key is made for that match and named in the greeting. The move that
  posts the greeting comes from a chain account, and that ties the two. Whether to sign matches with the
  account's own key instead is undecided.
- **How Xaya behaves** is taken here from the roguelike's code and documents, not from a fresh reading of
  Xaya's own. Check it against the current framework before building.

## A player who goes quiet

Not built. This is the design the open point above needs, written down so that it is not lost.

**Two attacks, and one rule cannot stop both.** A player who is losing can stop answering. A player who is
winning can be knocked off the network: the two machines are connected directly, so each knows the other's
address. From the other machine, and from any record, the two look the same. A record shows what was signed,
never what was not sent, so nobody can prove that a player was offline, or that it was not.

| If a silent player | A loser who stalls | A player who is knocked off |
| --- | --- | --- |
| forfeits | loses, as it should | loses, and whoever did it wins |
| is not ruled on | gets away without the loss | loses nothing |

The second row is the cheaper mistake: a stall saves a stake, a forced forfeit takes one. So the game's own
window gives no win for a turn that ran out of time or a connection that was lost, and the processor as built
makes such a match void (`chain/PLAN.md`, "Decided").

**What can be proved instead.** Not "this player was offline", but "this player did not put its next message
on the chain within so many blocks of being asked". Every node sees the same chain and the same block heights,
so that needs no referee. The chain is the one channel both players share and neither controls:

1. A player whose opponent has gone quiet posts a **call**: the match, the turn, and its own next message of
   that turn, signed as every message is.
2. The other player must post its own message of the same place within the window. It may do so from any
   connection it can find. One that does not has forfeited, and the processor rules by itself.
3. The two then go on directly if they can. If not, the next message is called for the same way.

The message itself has to be posted, not a bare "I am here". A player who only had to show it was present
could answer every call at once and still never play, and nobody could say which of the two would not connect.

**A clock, so that calling cannot be a way to stall.** Each player has an allowance for the whole match,
counted in blocks, and a player's allowance runs only while a call is open and its own message is the one
missing. An honest player answers in a block or two and spends almost none. A player who lets every window run
to its end is out of allowance after a few calls, and has forfeited. A player who really is cut off has the
whole allowance, many minutes, to reach the chain some other way.

**What it costs.** A call is rare, and its turn is slow: a block, not a fifth of a second. Its size is the
message's. A turn message is under 1 kB. An ask or an answer on a sight turn is far larger: on 2 by 2 blocks a
machine sends about 33 kB a sight test, and on exact tiles about 74 kB ([speed.md](speed.md)), a third more as
base64. Whether a move of that size is affordable has not been measured, and the processor would have to know
which message is owed next, which it does not track today. It need not check what a called message says: the
dispute does that afterwards, as for any other message.

**What it does not settle.** A player kept off the whole network for longer than its allowance loses. Every
system without a trusted referee has that edge, and the allowance only chooses where it is. Being made to
reconnect again and again is a nuisance the clock does not stop; a relay between the players, so that neither
learns the other's address, takes away the cheap way to do it, and is not built either.

## What a chain does not change

The fog is kept by PSI, with or without a chain. A cheat that lies in a message still sees what it lied for
until the match ends. A chain makes the penalty automatic, the stake real and the judge neutral. It does not
make the lie impossible; [enforcement.md](enforcement.md) says what that would take.
