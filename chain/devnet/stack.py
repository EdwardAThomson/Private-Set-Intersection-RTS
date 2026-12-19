"""
The local stack the tests here run on: a local EVM chain (anvil), the Xaya X bridge and psirtsd, and a small
class to send moves, mine blocks and read the game's state. See test.py and play.py.
"""

from xayax.eth import Environment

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
BRIDGE = shutil.which ("xayax-eth") or "/usr/local/bin/xayax-eth"

GAME_ID = "psirts"
# The rules' constants (chain/rules.hpp).
STARTING_POINTS = 100
SHOW_BLOCKS = 900
CLAIM_BLOCKS = 900
# Gas for one move: room for what a player shows after a whole game.
MOVE_GAS = 20000000

log = logging.getLogger ("devnet")


def ports (start):
  while True:
    yield start
    start += 1


class Game:
  """The chain and the processor together: send moves, mine, read the state."""

  def __init__ (self, env, rpc):
    self.env = env
    self.rpc = rpc
    self.sent = []

  def state (self):
    return self.rpc.getcurrentstate ()

  def move (self, name, mv):
    """Sends a move for a name. `mv` is the move itself, as an object or as a line of JSON. It is sent with
    room for a long one (what a player shows is some kilobytes), and is in the next block mined."""
    if isinstance (mv, str):
      mv = json.loads (mv)
    registry = self.env.contracts.registry
    text = json.dumps ({"g": {GAME_ID: mv}}, separators=(",", ":"))
    sent = registry.functions.move ("p", name, text, 2**256 - 1, 0, "0x" + "00" * 20) \
        .transact ({"from": self.env.contracts.account, "gas": MOVE_GAS})
    self.sent.append ((sent, name, len (text)))

  def mine (self, blocks=1):
    """Mines blocks and waits until the processor has taken them."""
    before = self.state ()["height"]
    self.env.generate (blocks)
    # A move that the chain itself turned down (out of gas, say) would otherwise look like a refused one.
    w3 = self.env.contracts.registry.w3
    for sent, name, size in self.sent:
      receipt = w3.eth.wait_for_transaction_receipt (sent, timeout=30)
      if receipt.status != 1:
        raise RuntimeError ("the chain turned down a move of %d bytes by %s" % (size, name))
    self.sent = []
    deadline = time.time () + 180 + blocks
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


def run (names, scenes):
  """Starts the stack, registers the names, and calls each of `scenes` with a Game."""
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

      for name in names:
        e.register ("p", name)
      game = Game (e, rpc)
      game.mine ()
      assert game.state ()["gamestate"] == {"names": [], "matches": []}

      for scene in scenes:
        scene (game)
      assert daemon.poll () is None, "psirtsd stopped"
      log.info ("ALL PASSED")
    finally:
      daemon.terminate ()
      daemon.wait ()
  shutil.rmtree (base, ignore_errors=True)
