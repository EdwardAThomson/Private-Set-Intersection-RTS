#!/usr/bin/env python3

"""
Whole games on a chain, with every move written by the game's own tool (crates/chain, `chain-moves`) from what
a player's machine saved. Two scripted players play each game to its end off the chain, as two halves.

  1. An honest game. The loser will not say it lost. The winner disputes, both show, nothing is held up, and the
     processor replays the game and pays the winner.
  2. A game in which the second player's machine mints money from turn 100. The first player disputes, both
     show, and its machine replays what the other showed, finds the first false message and holds up that one
     signed entry. The processor rules fraud.

Needs the framework (chain/setup.sh), the build (cmake -S chain -B chain/build && cmake --build chain/build -j)
and the game's tools (cargo build --release -p split -p chain). Run it with the bridge's Python, as test.py.
It takes a few minutes: each game is played, audited by a player's machine, and replayed by the processor.
"""

from stack import CHAIN, CLAIM_BLOCKS, STARTING_POINTS, log, run

import os.path
import subprocess
import sys
import tempfile

TOOLS = os.path.join (os.path.dirname (CHAIN), "target", "release")
PLAY = os.path.join (TOOLS, "split-play")
MOVES = os.path.join (TOOLS, "chain-moves")


def played (name, *more):
  """Two scripted players play a whole game on the crossing map; the folder its files are saved in."""
  folder = tempfile.mkdtemp (prefix="psirts_%s_" % name)
  log.info ("playing %s game off the chain..." % name)
  out = subprocess.run ([PLAY, "crossing", "blocks", "0", "2", "--save", folder, "--match", name, *more],
                        check=True, capture_output=True, text=True).stdout
  log.info (out.splitlines ()[1])
  return folder


def tool (folder, *args):
  """One move from the game's tool, or None with its reason when it has nothing to send."""
  ran = subprocess.run ([MOVES, folder, *[str (a) for a in args]], capture_output=True, text=True)
  if ran.stderr.strip ():
    short = [str (a) if len (str (a)) < 40 else "..." for a in args]
    log.info ("chain-moves %s: %s" % (" ".join (short), ran.stderr.strip ()))
  if ran.returncode == 1:
    return None
  assert ran.returncode == 0, ran.stderr
  return ran.stdout.strip ()


def begin (game, folder, number, host, guest, stake):
  game.move (host, tool (folder, "host", stake))
  game.mine ()
  game.move (guest, tool (folder, "join", number, stake))
  game.mine ()
  m = game.match (number)
  assert m["state"] == "playing" and m["host"] == host and m["guest"] == guest, m


def show (game, folder, number, host, guest):
  """A dispute by the host, in which both show: each move is some kilobytes."""
  game.move (host, tool (folder, "dispute", number))
  game.mine ()
  game.move (host, tool (folder, "show", 0, number))
  game.move (guest, tool (folder, "show", 1, number))
  game.mine ()
  m = game.match (number)
  assert m["state"] == "disputed" and m["shown"] == [True, True], m
  return m["showing"]


def honest (game):
  log.info ("=== 1. An honest game whose loser will not say so ===")
  folder = played ("honest")
  begin (game, folder, 1, "alice", "bob", 30)

  # Alice's machine holds what both showed when the game ended, and audits it: this is the result to send.
  result = tool (folder, "next", 0, 1)
  log.info ("alice's machine: %s" % result)
  assert '"l":[0,1]' in result, "the first player wins this game"
  game.move ("alice", result)
  game.mine ()
  assert game.match (1)["said"] == [True, False]

  # Bob says nothing. Alice disputes, and both show.
  showing = show (game, folder, 1, "alice", "bob")
  # Alice's machine reads what bob showed from the chain and finds nothing false: the result again, no claim.
  assert tool (folder, "next", 0, 1, showing[1]) == result

  log.info ("mining %d blocks; the processor replays the game" % CLAIM_BLOCKS)
  game.mine (CLAIM_BLOCKS)
  m = game.match (1)
  assert m["state"] == "closed" and m["outcome"] == "ruled" and m["loser"] == 1, m
  assert str (m["turns"]) in result
  assert game.points ("alice") == STARTING_POINTS + 30
  assert game.points ("bob") == STARTING_POINTS - 30
  assert game.name ("bob")["frauds"] == 0
  log.info ("PASS: ruled from the replay, %d turns, bob lost; alice has %d points, bob %d"
            % (m["turns"], game.points ("alice"), game.points ("bob")))


def hacked (game):
  log.info ("=== 2. A hacked client, found by the other player's machine ===")
  folder = played ("hacked", "--cheat", "mint", "--at", "100")
  begin (game, folder, 2, "carol", "dave", 30)

  showing = show (game, folder, 2, "carol", "dave")
  # Dave's machine has nothing to hold up. Carol's replays what dave showed, read from the chain.
  assert tool (folder, "next", 1, 2, showing[0]) is None
  claim = tool (folder, "next", 0, 2, showing[1])
  assert claim is not None and claim.startswith ('{"c":'), claim
  game.move ("carol", claim)
  game.mine ()
  assert game.match (2)["claims"] == 1

  log.info ("mining %d blocks; the processor rules" % CLAIM_BLOCKS)
  game.mine (CLAIM_BLOCKS)
  m = game.match (2)
  assert m["state"] == "closed" and m["outcome"] == "fraud" and m["loser"] == 1, m
  assert game.points ("carol") == STARTING_POINTS + 30
  assert game.points ("dave") == STARTING_POINTS - 30
  assert game.name ("dave")["frauds"] == 1
  log.info ("PASS: fraud by dave; carol has %d points, dave %d" % (game.points ("carol"), game.points ("dave")))


if __name__ == "__main__":
  for binary in [PLAY, MOVES]:
    if not os.path.exists (binary):
      sys.exit ("%s is not built: cargo build --release -p split -p chain" % binary)
  run (["alice", "bob", "carol", "dave"], [honest, hacked])
