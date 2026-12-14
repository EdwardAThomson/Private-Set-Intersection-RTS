# After a cheat is found: who judges, and what could stop it sooner

The game as built does one thing about a lying client: it proves the lie afterwards. This document sets out
what can be built on that proof, and what it would take to stop a lie as it is told. **The first two rows of
the first table are built**: the players themselves, and a judge for a ladder or a tournament. The rest are
options, with what each would cost.

## The options in short

Catch it afterwards, then act on the verdict:

1. **The two players** (built). Each machine audits at the end. Nothing follows but knowing.
2. **A tournament or ladder server** (built: `crates/judge`, [below](#the-judge-as-built)). It is sent each
   match, runs the audit itself and keeps a table.
3. **A deposit.** Each player stakes something; fraud, or refusing to reveal, loses it.
4. **A blockchain.** A contract holds the deposits and commitments and pays out on the verdict.

Catch it during the match:

5. **A referee holding both keys in escrow.** It audits a few turns behind and stops the match at the first lie.
6. **Audit on a delay, between the players.** Considered and rejected: it is a map hack on a delay (below).

Stop the lie as it is told:

7. **A proof with every message.** No audit needed; far more work each turn.
8. **Trusted hardware.** The client runs in an enclave that attests it is the honest program.

## What the audit gives you

After a match, a record of under half a megabyte and each player's key and orders are enough for anyone to
reach one of these verdicts, and to reach the same one as anyone else:

- **Honest**, with who lost.
- **Fraud**, with the player, the turn and the message. The honest player is never the one named.
- **Wrong key**: a player showed a key that is not the one it committed to.
- **Not audited**: a player would not show its key.

The verdict is a fact that can be checked by replaying. What is done with it is a separate matter, and needs
someone or something with the power to act.

## Who can be the judge

| Judge | What it does | What it needs | What it cannot do |
| --- | --- | --- | --- |
| **The two players** (built) | Each machine audits the match when it ends and shows the verdict | Nothing more | Nothing follows from the verdict but knowing. A cheat can simply leave |
| **A ladder or tournament server** (built) | Players send it the record and their reveals; it runs the audit and records the result, a forfeit or a ban | A server that is trusted to apply the verdict, and accounts worth keeping. It never sees a match in play, and it need not be trusted about the facts: anyone can re-run its audit | Stop a throwaway account, unless accounts cost something |
| **A referee holding keys in escrow** | Each player gives the referee its master key before the match. The referee can audit while the match is played, a few turns behind, and stop it at the first lie | A referee trusted to keep the keys secret until the end: with both keys it can see the whole map. A machine in the middle again, though it relays no game traffic | Be removed from the trust: it is a trusted third party, kept small |
| **A deposit** | Each player stakes something before the match, held by the judge. A fraud verdict, or refusing to reveal, loses it | One of the judges above, and something to stake | Deter a cheat for whom the stake is small beside the prize |
| **A blockchain** | A contract holds the deposits, the two commitments and, at the end, a hash of the record. It pays out on the verdict | See below | See below |

## The judge as built

`crates/judge` is the second row: a small server that players' machines report to when a match ends
(`psi-rts --judge ADDRESS:PORT`; [how to run it](playing.md#a-judge)).

- **What it is sent.** The record of the match, and what each player showed afterwards: its key and orders,
  under its signature. Either machine sends what it has, and both do.
- **What it does.** It checks every signature, plays the match again as the audit does (about 20 seconds for a
  whole match), and writes the ruling to a table: won, lost, drawn, unfinished, fraud, or did not show its key.
- **It need not be trusted about the facts.** Everything that counts against a player is signed by that
  player, so anyone handed the same report reaches the same ruling. What the judge is trusted with is keeping
  the table.
- **A player cannot be framed.** Each message is signed for its match, its turn and its kind, and what a
  player shows is signed too. The other player cannot move a message, or hand in the right key with other
  orders, and have the blame fall on its opponent: such a report is refused.
- **A loser cannot cut the record short.** The judge rules on the longest sound record it was handed, and each
  machine reports for itself.
- **A player who will not show its key is named.** If one player's key arrives and the other's does not within
  the judge's wait (a minute unless set), the ruling says who did not show. A key that comes later replaces it.
- **A name lasts.** A player is known by its signing key, kept in a file from match to match (`--key FILE`).

What it does not do:

- **A new key is a new name.** A cheat can throw its key away and start again with an empty line. A ladder
  that matters needs names that cost something: an account, a fee, a deposit.
- **Two players who agree can trade wins.** The judge sees honest matches and counts them.
- **"Did not show its key" is only as good as the reports.** A player whose machine reports to the judge is
  safe, since its own report carries its key. One who never reports can be said by its opponent not to have
  shown, and the judge cannot tell. A match only counts if both players agreed to that judge.
- **It applies nothing.** It keeps the table. A ban, a forfeit or a prize is for whoever runs the ladder.
- **It is small.** One audit at a time, no accounts, no encryption of the connection, and a table in a text
  file. It shows that the piece works, and is not a service.

## A blockchain as judge

A chain is a judge that nobody runs and that holds deposits without being trusted. It fits this design in
one respect: everything it would need is already a commitment, a signature or a hash. The steps would be:

1. Before the match both players post their greetings, which hold the commitment to the master key and the
   public signing key, and lock a deposit.
2. The match is played off the chain, exactly as now. Nothing about a turn is posted.
3. At the end both post the hash of the record and reveal their keys and orders, or lose the deposit for not
   doing so within a time limit. That answers the player who will not reveal.
4. The verdict has to reach the chain. Replaying a whole match inside a contract is far too much work, so
   one of two known methods would be needed:
   - **A challenge game.** Either player may claim fraud at a named message. The two then narrow the dispute,
     step by step, to one small piece of work that the contract can check itself. This is how optimistic
     rollups settle disputes, and it suits an audit that already names a single message.
   - **A proof.** The accuser, or anyone, posts a succinct proof that the audit program, run on this record
     and these reveals, gives this verdict. The contract checks the proof and not the match.

What this costs: a contract and its fees, a wait for the challenge period, and real engineering in either
method. What it does not change: the cheat still sees what it lied for during the match. A chain makes the
penalty automatic and the judge neutral. It does not make the lie impossible.

[xaya.md](xaya.md) sets out a third way, in which the chain's own nodes run the audit and no contract has to.

None of this is built. The audit is an offline program whose verdict any of these judges can read, and the
signatures that let the judge above take a report from anyone are what a contract would check too.

## Stopping a lie as it is told

Prevention, as against detection, means a machine must be unable to send a false message at all. Two ways are
known, and both are well beyond this showcase.

- **A proof with every message.** Each ask and answer would carry a zero-knowledge proof that it follows
  from the state the player committed to last turn and from the game's rules, without showing that state.
  The other machine checks the proof and refuses the message if it fails. This removes the need for an audit
  and for revealing orders afterwards. The cost is proving the game's whole rule set every turn, many times
  the work of the sight test itself, and it is research, not engineering.
  A much smaller proof is cheap and could be added today: that a machine used one and the same secret for
  every point of an answer (a Chaum-Pedersen proof of equal discrete logarithms, about the work of one more
  sight test). It stops one narrow lie, an answer made with mixed secrets, and proves nothing about whether
  the set behind the answer is true. There is no proof system of either size in this repository now.
- **Trusted hardware.** Each client runs inside a sealed enclave that attests to the other that it is the
  honest program. The lie becomes impossible so long as the hardware holds, and the trust moves to the
  hardware's maker and to every flaw found in such enclaves.

### Why the players cannot audit each other on a delay

It is tempting to have each player reveal its secrets for old turns, say thirty seconds behind, so that the
other machine audits as the match goes and a lie is found in half a minute. **This does not work, and should
not be built.** To replay a turn the auditor must be shown the other side's whole state at that turn: every
unit, every building, its money and its orders. Thirty seconds late is still a map hack. Buildings do not
move, an army is rarely far from where it was, and what a player was building says what is coming. A longer
delay only makes the picture older, and it never becomes safe while the match is being played.

A partial reveal fails the same way. Checking only that an ask was honest needs the asker's unit positions,
and checking only that an answer was honest needs everything the answerer had on the map.

So an audit during the match needs someone who is not the opponent to hold the secrets (the referee above),
or a proof that shows nothing (the first option of this section). Between the two players alone, the reveal
has to wait until the match is over.

## What it still would not touch

Whatever the judge, none of this reaches a player who tells a friend what they see, or a program that plays
better than a person could. See [limits](limits.md).
