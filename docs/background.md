# Background: map hacks, and what has been tried

## Why a map hack is possible

Most real-time strategy games keep their players in step by having every machine run the whole game. Only
the players' orders cross the network, and each machine works out the same result from them. Ensemble
Studios described the method for Age of Empires in
[1500 Archers on a 28.8](https://www.gamedeveloper.com/programming/1500-archers-on-a-28-8-network-programming-in-age-of-empires-and-beyond)
(Bettner and Terrano, 2001), and it is still how the genre works, because it sends very little however many
units there are.

The price is that every machine holds everything. Fog of war is then only a rule in the drawing code: the
enemy army is in memory, and the game chooses not to show it. A map hack is a program that reads that memory,
or changes the rule, and shows it. It sends nothing unusual and changes nothing in the game, so the other
player's machine cannot tell.

## It is a real problem in big games

Players of long-lived competitive games report it year after year. For Age of Empires II: Definitive Edition
the official forum has threads such as
[Maphack is possible on DE](https://forums.ageofempires.com/t/maphack-is-possible-on-de/111771) and
[How often do you get maphackers in your games?](https://forums.ageofempires.com/t/how-often-do-you-get-maphackers-in-your-games/252854).
These are players' reports, not measurements, but they show the worry is live in a game that still has a
large ranked ladder. In 2011 researchers at Stanford built a tool, Kartograph, that lifted the fog in
real-time strategy games by reading memory alone, and noted that it could not be detected from outside.

## The usual answers

| Answer | How it works | What it costs |
| --- | --- | --- |
| Anti-cheat software | Watches the player's computer for known hacks | An arms race; it must run deep in the player's system, and a hack that only reads is hard to see |
| Replay review | Looks for play that knew too much | After the fact, by judgment; a careful cheater hides it |
| A trusted server | The server runs the game and sends each player only what they can see | Servers to run and pay for, and the players must trust whoever runs them |
| Cryptography between the players | Neither machine is ever sent what its player cannot see | More work and more bytes each turn; this repository measures how much |

## The cryptographic answer, and earlier work

The idea is not new here, and credit is due.

- **OpenConflict** (Bursztein, Hamburg, Lagarenne and Boneh, IEEE Symposium on Security and Privacy, 2011):
  [OpenConflict: Preventing Real Time Map Hacks in Online Games](https://elie.net/publication/openconflict-preventing-real-time-map-hacks-in-online-games).
  The same group that built Kartograph proposed protocols that share game state so that each client holds
  only what it may see, and measured them against a thousand StarCraft II replays.
- **Edward Thomson's 2020 post**,
  [Preventing cheaters in Fog Of War Games](https://edward-thomson.medium.com/preventing-cheaters-in-fog-of-war-games-69f202fbe107),
  and his C++ library
  [Private-Set-Intersection](https://github.com/EdwardAThomson/Private-Set-Intersection), which this
  repository ports to Rust and builds on.

## What this repository adds

A whole small game built this way from the start, in the open, that anyone can run: two machines that share
nothing but signed messages, in one program, over a network, or in a browser tab. Around it are the parts a
paper leaves out: what it costs in time and bytes on ordinary hardware and in a browser
([speed](speed.md)), an audit that names a client that lied ([plan](plan.md)), and a plain list of what
none of this protects against ([limits](limits.md)).
