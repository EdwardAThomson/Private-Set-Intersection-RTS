#!/usr/bin/env python3

"""
The processor on a chain, end to end, on this machine: a local EVM chain (anvil), the Xaya X bridge and psirtsd.

  1. Two names host and join a match and say the same result: the winner is paid.
  2. A match in which the second player's machine was hacked (it minted money at turn 3). The cheat says it
     won; the other disputes, both show, the false entry is held up, and the processor's ruling takes the
     cheat's stake.

The bytes are those of real matches (chain/tests/data). Needs the framework (chain/setup.sh) and the build
(cmake -S chain -B chain/build && cmake --build chain/build -j). Run it with the bridge's Python:

  /path/to/xayax/.venv/bin/python chain/devnet/test.py
"""

from xayax.eth import Environment

import base64
import json
import jsonrpclib
import logging
import os
import os.path
import random
import shutil
import subprocess
import sys
import time

# Foundry (anvil) may be in the home folder and not on the path.
foundry = os.path.join (os.path.expanduser ("~"), ".foundry", "bin")
if foundry not in os.environ.get ("PATH", ""):
  os.environ["PATH"] = foundry + ":" + os.environ.get ("PATH", "")

CHAIN = os.path.dirname (os.path.dirname (os.path.abspath (__file__)))
DAEMON = os.path.join (CHAIN, "build", "psirtsd")
DATA = os.path.join (CHAIN, "tests", "data")
BRIDGE = shutil.which ("xayax-eth") or "/usr/local/bin/xayax-eth"

GAME_ID = "psirts"
# The rules' constants (chain/rules.hpp).
STARTING_POINTS = 100
SHOW_BLOCKS = 900
CLAIM_BLOCKS = 900

log = logging.getLogger ("devnet")


def data (name):
  """A file of a real match, as base64 for a move."""
  with open (os.path.join (DATA, name), "rb") as f:
    return base64.b64encode (f.read ()).decode ("ascii")


def ports (start):
  while True:
    yield start
    start += 1


class Game:
  """The chain and the processor together: send moves, mine, read the state."""

  def __init__ (self, env, rpc):
    self.env = env
    self.rpc = rpc

  def state (self):
    return self.rpc.getcurrentstate ()

  def move (self, name, mv):
    self.env.move ("p", name, json.dumps ({"g": {GAME_ID: mv}}))

  def mine (self, blocks=1):
    """Mines blocks and waits until the processor has taken them."""
    before = self.state ()["height"]
    self.env.generate (blocks)
    deadline = time.time () + 60 + blocks
    while time.time () < deadline:
      now = self.state ()
      if now["height"] >= before + blocks and now["state"] == "up-to-date":
        return
      time.sleep (0.1)
    raise RuntimeError ("the processor did not reach block %d" % (before + blocks))

  def match (self, number):
    for m in self.state ()["gamestate"]["matches"]:
      if m["id"] == number:
        return m
    raise AssertionError ("there is no match %d" % number)

  def name (self, name):
    for n in self.state ()["gamestate"]["names"]:
      if n["name"] == name:
        return n
    return None

  def points (self, name):
    row = self.name (name)
    return STARTING_POINTS if row is None else row["points"]


def agreed (game):
  log.info ("=== 1. A match both players agree on ===")
  game.move ("carol", {"h": {"g": data ("other-hello0"), "s": 20}})
  game.mine ()
  m = game.match (1)
  assert m["state"] == "open" and m["host"] == "carol" and m["stake"] == 20, m
  assert game.points ("carol") == STARTING_POINTS - 20
  # Whoever would join reads the host's greeting from the state.
  assert m["greetings"][0] == data ("other-hello0")
  log.info ("carol hosted match 1 for 20 points")

  # A host's greeting does not join it, nor another stake, nor a move that is no move.
  game.move ("dave", {"j": {"m": 1, "g": data ("hello0"), "s": 20}})
  game.move ("dave", {"j": {"m": 1, "g": data ("other-hello1"), "s": 19}})
  game.move ("dave", {"j": {"m": 1}})
  game.move ("dave", "hello")
  game.mine ()
  assert game.match (1)["state"] == "open"
  assert game.points ("dave") == STARTING_POINTS

  game.move ("dave", {"j": {"m": 1, "g": data ("other-hello1"), "s": 20}})
  game.mine ()
  m = game.match (1)
  assert m["state"] == "playing" and m["guest"] == "dave", m
  assert len (m["matchid"]) == 64
  log.info ("dave joined; the match is %s" % m["matchid"])

  # Off the chain they play. Dave lost after 1200 turns, and both say so.
  game.move ("carol", {"r": {"m": 1, "t": 1200, "l": [0, 1]}})
  game.mine ()
  assert game.match (1)["state"] == "playing"
  game.move ("dave", {"r": {"m": 1, "t": 1200, "l": [0, 1]}})
  game.mine ()
  m = game.match (1)
  assert m["state"] == "closed" and m["outcome"] == "agreed" and m["loser"] == 1, m
  assert game.points ("carol") == STARTING_POINTS + 20
  assert game.points ("dave") == STARTING_POINTS - 20
  assert game.name ("carol")["won"] == 1 and game.name ("dave")["lost"] == 1
  log.info ("PASS: both said dave lost; carol has %d points, dave %d"
            % (game.points ("carol"), game.points ("dave")))


def disputed (game):
  log.info ("=== 2. A hacked client, disputed ===")
  game.move ("alice", {"h": {"g": data ("hello0"), "s": 30}})
  game.mine ()
  game.move ("bob", {"j": {"m": 2, "g": data ("hello1"), "s": 30}})
  game.mine ()
  assert game.match (2)["state"] == "playing"

  # Bob's machine minted money at turn 3. He says he won; alice does not agree and disputes.
  game.move ("bob", {"r": {"m": 2, "t": 8, "l": [1, 0]}})
  game.mine ()
  game.move ("alice", {"d": {"m": 2}})
  game.mine ()
  m = game.match (2)
  assert m["state"] == "disputed" and m["shown"] == [False, False], m
  log.info ("alice disputed match 2")

  # Each shows its master key and orders. Bob cannot show alice's for her.
  game.move ("bob", {"s": {"m": 2, "x": data ("cheat-shown0")}})
  game.mine ()
  assert game.match (2)["shown"] == [False, False]
  game.move ("alice", {"s": {"m": 2, "x": data ("cheat-shown0")}})
  game.move ("bob", {"s": {"m": 2, "x": data ("cheat-shown1")}})
  game.mine ()
  assert game.match (2)["shown"] == [True, True]
  log.info ("both showed")

  # Alice's machine replays bob's side from what he showed and finds his message of turn 3 is not the one an
  # honest machine sends. She holds up that one signed entry.
  game.move ("alice", {"c": {"m": 2, "x": data ("cheat-claim-false")}})
  game.mine ()
  assert game.match (2)["claims"] == 1
  assert game.match (2)["state"] == "disputed"

  log.info ("mining %d blocks, to the end of the time for claims" % CLAIM_BLOCKS)
  game.mine (CLAIM_BLOCKS)
  m = game.match (2)
  assert m["state"] == "closed" and m["outcome"] == "fraud" and m["loser"] == 1, m
  assert game.points ("alice") == STARTING_POINTS + 30
  assert game.points ("bob") == STARTING_POINTS - 30
  assert game.name ("bob")["frauds"] == 1
  log.info ("PASS: the ruling is fraud by bob; alice has %d points, bob %d"
            % (game.points ("alice"), game.points ("bob")))


def again (game):
  log.info ("=== 3. The same greetings again ===")
  # The same two greetings are not a match twice, so this one cannot be joined.
  game.move ("alice", {"h": {"g": data ("hello0"), "s": 5}})
  game.mine ()
  game.move ("bob", {"j": {"m": 3, "g": data ("hello1"), "s": 5}})
  game.mine ()
  assert game.match (3)["state"] == "open"
  log.info ("PASS: match 2's greetings did not make a second match")


def main ():
  logging.basicConfig (level=logging.INFO, format="%(asctime)s [%(name)s] %(message)s", stream=sys.stderr)
  if not os.path.exists (DAEMON):
    sys.exit ("psirtsd is not built: cmake -S chain -B chain/build && cmake --build chain/build -j")

  base = "/tmp/psirts_devnet_%08x" % random.getrandbits (32)
  os.makedirs (base)
  numbers = ports (random.randint (10000, 30000))
  port = next (numbers)
  folder = os.path.join (base, "gsp")
  os.makedirs (folder)

  env = Environment (base, numbers, BRIDGE)
  with env.run () as e:
    e.generate (10)
    args = [
      DAEMON,
      "--xaya_rpc_url=%s" % e.getXRpcUrl (),
      "--xaya_rpc_protocol=2",
      "--xaya_rpc_wait",
      "--game_rpc_port=%d" % port,
      "--datadir=%s" % folder,
    ]
    log.info ("starting %s" % " ".join (args))
    daemon = subprocess.Popen (args, env=dict (os.environ, GLOG_log_dir=folder))
    try:
      rpc = jsonrpclib.ServerProxy ("http://localhost:%d" % port)
      deadline = time.time () + 60
      while True:
        try:
          if rpc.getcurrentstate ()["state"] == "up-to-date":
            break
        except Exception:
          if daemon.poll () is not None:
            sys.exit ("psirtsd stopped with %d; its log is in %s" % (daemon.returncode, folder))
        if time.time () > deadline:
          sys.exit ("psirtsd did not come up; its log is in %s" % folder)
        time.sleep (0.5)
      log.info ("psirtsd is following the chain")

      for name in ["alice", "bob", "carol", "dave"]:
        e.register ("p", name)
      game = Game (e, rpc)
      game.mine ()
      assert game.state ()["gamestate"] == {"names": [], "matches": []}

      agreed (game)
      disputed (game)
      again (game)
      assert daemon.poll () is None, "psirtsd stopped"
      log.info ("ALL PASSED")
    finally:
      daemon.terminate ()
      daemon.wait ()
  shutil.rmtree (base, ignore_errors=True)


if __name__ == "__main__":
  main ()
