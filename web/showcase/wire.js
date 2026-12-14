// The page is the wire. It starts two machines, each a worker with its own memory, and carries between them
// exactly what two computers would send each other. It shows each machine's own picture, and everything that
// crosses.

const SIZE = [760, 600];
const TURN_MS = 200;
const KINDS = { ask: "ask", answer: "answer", turn: "turn" };
const $ = (id) => document.getElementById(id);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

let match = null;

class Machine {
  constructor(player) {
    this.player = player;
    this.worker = new Worker("worker.js");
    this.waiting = new Map();
    this.next = 1;
    this.worker.onmessage = ({ data }) => {
      const { done, failed } = this.waiting.get(data.id);
      this.waiting.delete(data.id);
      const who = player === 2 ? "the referee" : `player ${player + 1}`;
      data.error ? failed(new Error(`${who}: ${data.error}`)) : done(data);
    };
  }

  call(op, more = {}) {
    return new Promise((done, failed) => {
      const id = this.next++;
      this.waiting.set(id, { done, failed });
      this.worker.postMessage({ id, op, ...more });
    });
  }
}

function hex(bytes, count) {
  const shown = Array.from(bytes.slice(0, count), (b) => b.toString(16).padStart(2, "0")).join(" ");
  return bytes.length > count ? `${shown} ...` : shown;
}

const KINDS_OF_THING = ["Headquarters", "Power plant", "Refinery", "Barracks", "Factory", "Turret", "Scout", "Infantry", "Tank", "Artillery", "Harvester"];

// Parts each with its length before it, four bytes, low byte first: how several things go through one door.
function joined(parts) {
  const blob = new Uint8Array(parts.reduce((sum, part) => sum + 4 + part.length, 0));
  let at = 0;
  for (const part of parts) {
    new DataView(blob.buffer).setUint32(at, part.length, true);
    blob.set(part, at + 4);
    at += 4 + part.length;
  }
  return blob;
}

const size = (bytes) => (bytes < 1000 ? `${bytes} B` : `${(bytes / 1000).toFixed(1)} kB`);

class Match {
  constructor() {
    this.machines = [new Machine(0), new Machine(1)];
    // Someone who watches the wire: it is sent each message as it crosses and nothing else until the end.
    this.referee = new Machine(2);
    this.cheat = 0;
    this.judged = false;
    this.wanted = false;
    // What each player had at the last sight test, for a search of the other machine's memory.
    this.census = [null, null];
    this.scanned = null;
    this.verdict = null;
    this.turn = 0;
    this.last = [null, null];
    this.sent = [0, 0];
    this.byKind = { ask: 0, answer: 0, turn: 0 };
    this.messages = 0;
    this.testMs = [0, 0];
    this.over = false;
    this.stopped = false;
    this.error = null;
    this.frames = 0;
  }

  async begin() {
    const [map, block] = [Number($("map").value), Number($("sight").value)];
    [this.map, this.block] = [map, block];
    await this.referee.call("fresh");
    const hellos = await Promise.all(
      this.machines.map((machine, player) => {
        // Each machine's secrets come from the browser's source of randomness and go to that machine only.
        const bytes = crypto.getRandomValues(new Uint8Array(64));
        const style = player === 0 ? 0 : 2;
        return machine.call("begin", { player, map, block, style, width: SIZE[0], height: SIZE[1], bytes });
      }),
    );
    await Promise.all(this.machines.map((machine, player) => machine.call("meet", { bytes: hellos[1 - player].bytes })));
    this.hellos = hellos.map(({ bytes }) => bytes);
    this.note(0, "hello", hellos[0].bytes);
    this.note(1, "hello", hellos[1].bytes);
  }

  // Writes down one message that crossed, from `player` to the other.
  note(player, kind, bytes) {
    this.sent[player] += bytes.length;
    this.messages += 1;
    if (kind in this.byKind) {
      this.byKind[kind] += bytes.length;
      this.referee.call("witness", { bytes: bytes.slice() }).catch((error) => this.fail(error));
    }
    const row = document.createElement("li");
    row.className = `p${player + 1}`;
    const arrow = player === 0 ? "1 → 2" : "2 → 1";
    row.innerHTML = `<b>${arrow}</b> <i>${kind}</i> <span>${size(bytes.length)}</span> <code>${hex(bytes, 10)}</code>`;
    const list = $("log");
    list.prepend(row);
    while (list.children.length > 60) list.lastChild.remove();
  }

  // A line in the list that is not a message: something that happened at one end.
  remark(text) {
    const row = document.createElement("li");
    row.className = "remark";
    row.textContent = text;
    $("log").prepend(row);
  }

  fail(error) {
    this.error = String(error.message ?? error);
    $("fault").textContent = this.error;
  }

  // Player 2's client becomes the hacked one chosen, or an honest one again, from this turn.
  async hack() {
    const chosen = Number($("cheat").value);
    if (chosen === this.cheat) return;
    this.cheat = chosen;
    await this.machines[1].call("hack", { cheat: chosen });
    const name = $("cheat").selectedOptions[0].textContent;
    this.remark(chosen ? `turn ${this.turn}: player 2's client is hacked: ${name}` : `turn ${this.turn}: player 2's client is honest again`);
    $("title2").textContent = chosen ? "Player 2's machine (hacked)" : "Player 2's machine";
  }

  // Takes the whole memory of one player's machine and looks through it for everything the other player has.
  // Only the page could do this: it stands in for someone with a debugger on that machine.
  async scan(player) {
    const census = this.census[1 - player];
    const out = $("scan");
    if (!census) {
      out.textContent = "Nothing to look for until the first sight test.";
      return;
    }
    const [{ bytes: memory }, { bytes: known }] = await Promise.all([this.machines[player].call("memory"), this.machines[player].call("known")]);
    const megabytes = (memory.length / 1e6).toFixed(1);
    const { bytes: found, ms } = await this.referee.call("scan", { bytes: joined([census, memory]) });
    const [things, places] = [new DataView(census.buffer), new DataView(found.buffer)];
    const held = new Set(Array.from({ length: known.length / 4 }, (_, at) => new DataView(known.buffer).getUint32(at * 4, true)));
    const rows = Array.from({ length: census.length / 20 }, (_, at) => ({
      id: things.getUint32(at * 20, true),
      kind: KINDS_OF_THING[census[at * 20 + 4]] ?? "Thing",
      x: things.getInt32(at * 20 + 8, true),
      y: things.getInt32(at * 20 + 12, true),
      at: places.getUint32(at * 4, true),
    }));
    const hits = rows.filter((row) => row.at !== 0xffffffff);
    this.scanned = { player, things: rows.length, found: hits.map((row) => row.id), held: [...held], bytes: memory.length };
    const [mine, theirs] = [player + 1, 2 - player];
    out.replaceChildren();
    const head = document.createElement("p");
    head.innerHTML = `<b>Player ${mine}'s machine, turn ${this.turn}.</b> All ${megabytes} MB of its memory was searched in ${ms.toFixed(0)} ms for player ${theirs}'s ${rows.length} units and buildings, each as this machine would hold it. <b>Found ${hits.length} of ${rows.length}.</b> ` +
      (hits.length ? "The ones found are what this machine was shown: in sight at the last test, or a building seen earlier." : "It has been shown none of them, so none are there to read.");
    const list = document.createElement("ul");
    for (const row of rows) {
      const item = document.createElement("li");
      const hit = row.at !== 0xffffffff;
      item.className = hit ? "hit" : "miss";
      // A unit that fired and has moved since is still held where it was seen: known, but not on this tile.
      const stale = !hit && held.has(row.id);
      if (stale) item.className = "stale";
      const where = hit ? `in memory at 0x${row.at.toString(16)}` : stale ? "not here in memory; held on an older tile" : "not in memory";
      item.textContent = `${row.kind} ${row.id} at ${row.x},${row.y}: ${where}`;
      list.append(item);
    }
    out.append(head, list);
  }

  // Both players show their keys and orders, and the referee plays both machines again from them.
  async audit() {
    if (this.judged) return;
    this.judged = true;
    this.over = true;
    const began = performance.now();
    const say = (text, kind = "") => {
      $("verdict").textContent = text;
      $("verdict").className = kind;
    };
    const ticking = setInterval(() => {
      say(`Both players have shown their keys. The referee is playing ${this.turn} turns again: ${((performance.now() - began) / 1000).toFixed(0)} s`);
    }, 250);
    try {
      const shown = await Promise.all(this.machines.map((machine) => machine.call("reveal")));
      shown.forEach(({ bytes }, player) => this.remark(`player ${player + 1} shows its key and orders: ${size(bytes.length)}`));
      const blob = joined([...this.hellos, ...shown.map(({ bytes }) => bytes)]);
      const { bytes } = await this.referee.call("judge", { map: this.map, block: this.block, bytes: blob });
      this.verdict = bytes;
      const [what, a, b] = bytes;
      const number = new DataView(bytes.buffer).getUint32(3, true);
      const seconds = ((performance.now() - began) / 1000).toFixed(0);
      if (what === 0) {
        const result = a && b ? "both lost at once" : a ? "player 2 won" : b ? "player 1 won" : "stopped before either had lost";
        say(`AUDIT: HONEST. All ${number} turns were played again in ${seconds} s and every message is the one an honest machine sends. Result: ${result}.`, "good");
      } else if (what === 1) {
        const message = ["ask (what it said it could see)", "answer (what it said it had there)", "turn message (its state, its shots, whether it had lost)"][b];
        say(`AUDIT: FRAUD by player ${a + 1} at turn ${number}, in its ${message}. An honest machine with that key and those orders sends other bytes. Found in ${seconds} s.`, "bad");
      } else {
        const text = [, , `player ${a + 1} showed a key that is not the one it promised`, `entry ${number} of the record is not signed by its sender`, "the record cannot be used", `player ${a + 1} ran out of room at turn ${number}`][what];
        say(`AUDIT: ${text}.`, "bad");
      }
    } catch (error) {
      say("");
      this.fail(error);
    }
    clearInterval(ticking);
  }

  async playTurn() {
    await this.hack();
    const [a, b] = this.machines;
    const asks = await Promise.all([a.call("start", { bytes: this.last[1] }), b.call("start", { bytes: this.last[0] })]);
    const test = [asks[0].ms, asks[1].ms];
    const sight = asks[0].bytes.length > 0;
    if (sight) {
      this.note(0, "ask", asks[0].bytes);
      this.note(1, "ask", asks[1].bytes);
      // Each answers the other's ask.
      const answers = await Promise.all([a.call("answer", { bytes: asks[1].bytes }), b.call("answer", { bytes: asks[0].bytes })]);
      this.note(1, "answer", answers[1].bytes);
      this.note(0, "answer", answers[0].bytes);
      const seen = await Promise.all([a.call("see", { bytes: answers[1].bytes }), b.call("see", { bytes: answers[0].bytes })]);
      for (const player of [0, 1]) this.testMs[player] = test[player] + answers[player].ms + seen[player].ms;
      // What a machine holds of the other side is as of this moment, until the next test.
      this.census = (await Promise.all([a.call("census"), b.call("census")])).map(({ bytes }) => bytes);
    }
    const ends = await Promise.all([a.call("end"), b.call("end")]);
    this.note(0, "turn", ends[0].bytes);
    this.note(1, "turn", ends[1].bytes);
    this.last = [ends[0].bytes, ends[1].bytes];
    this.turn += 1;

    // Each machine reads, under the other's signature, whether the other says it has lost.
    const conceded = await Promise.all([
      a.call("concedes", { bytes: ends[1].bytes.slice() }),
      b.call("concedes", { bytes: ends[0].bytes.slice() }),
    ]);
    const lost = [conceded[1].bytes[0] === 1, conceded[0].bytes[0] === 1];
    this.over = lost[0] || lost[1];
    const seconds = Math.max(0.1, (this.turn * TURN_MS) / 1000);
    await Promise.all(
      this.machines.map((machine, player) => {
        const state = !this.over ? 0 : lost[0] && lost[1] ? 3 : lost[player] ? 2 : 1;
        machine.call("cost", { ms: sight ? this.testMs[player] : 0, rate: this.sent[player] / seconds });
        return this.settle(player, state);
      }),
    );
    this.figures(seconds);
  }

  settle(player, state = 0) {
    const mine = $(`self${player + 1}`).checked;
    return this.machines[player].call("set", { state, scripted: mine ? 0 : 1, follow: mine ? 0 : 1 });
  }

  figures(seconds) {
    const total = this.sent[0] + this.sent[1];
    $("clock").textContent = `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, "0")}`;
    $("turns").textContent = this.turn;
    $("messages").textContent = this.messages;
    $("total").textContent = size(total);
    $("rate").textContent = `${(total / 2 / seconds / 1000).toFixed(0)} kB/s`;
    $("asks").textContent = size(this.byKind.ask);
    $("answers").textContent = size(this.byKind.answer);
    $("ends").textContent = size(this.byKind.turn);
    $("test1").textContent = `${this.testMs[0].toFixed(0)} ms`;
    $("test2").textContent = `${this.testMs[1].toFixed(0)} ms`;
  }

  async draw() {
    const now = performance.now();
    const pictures = await Promise.all(this.machines.map((machine) => machine.call("draw", { now })));
    pictures.forEach(({ bytes }, player) => {
      const canvas = $(`view${player + 1}`);
      if (bytes.length !== canvas.width * canvas.height * 4) return;
      canvas.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(bytes.buffer), canvas.width, canvas.height), 0, 0);
    });
    this.frames += 1;
  }

  async run() {
    try {
      await this.begin();
      while (!this.stopped) {
        const began = performance.now();
        const speed = Number($("speed").value);
        if (!this.over && !$("pause").checked) await this.playTurn();
        // A match played out is audited there and then; the picture goes on being drawn while it is.
        // So is one the person stops: between turns, so the record ends at the end of a turn.
        if ((this.over || this.wanted) && !this.judged) this.audit();
        do {
          await this.draw();
          await sleep(speed > 4 ? 0 : 30);
        } while (!this.stopped && performance.now() - began < TURN_MS / speed);
      }
    } catch (error) {
      this.fail(error);
    }
    for (const machine of [...this.machines, this.referee]) machine.worker.terminate();
  }

  stop() {
    this.stopped = true;
  }
}

function start() {
  if (match) match.stop();
  $("log").replaceChildren();
  $("fault").textContent = "";
  $("verdict").textContent = "";
  $("verdict").className = "";
  $("scan").replaceChildren();
  $("cheat").value = "0";
  $("title2").textContent = "Player 2's machine";
  match = new Match();
  window.showcase = match;
  match.run();
}

// The person's hand on a machine's picture goes to that machine and no further.
function hand(player) {
  const canvas = $(`view${player + 1}`);
  [canvas.width, canvas.height] = SIZE;
  const send = (kind, a = 0, b = 0) => match?.machines[player].call("input", { kind, a, b }).catch(() => {});
  const at = (event) => {
    const box = canvas.getBoundingClientRect();
    send(0, Math.round(((event.clientX - box.left) * canvas.width) / box.width), Math.round(((event.clientY - box.top) * canvas.height) / box.height));
  };
  canvas.addEventListener("mousemove", at);
  canvas.addEventListener("mousedown", (event) => {
    at(event);
    canvas.focus();
    send(event.button === 2 ? 3 : 1);
  });
  canvas.addEventListener("mouseup", (event) => event.button === 0 && send(2));
  canvas.addEventListener("contextmenu", (event) => event.preventDefault());
  const keys = { ArrowLeft: 0, KeyA: 0, ArrowRight: 1, KeyD: 1, ArrowUp: 2, KeyW: 2, ArrowDown: 3, KeyS: 3, KeyX: 4, KeyH: 5, Escape: 6 };
  for (const [type, down] of [["keydown", 1], ["keyup", 0]]) {
    canvas.addEventListener(type, (event) => {
      if (event.code in keys) {
        event.preventDefault();
        send(4, keys[event.code], down);
      }
    });
  }
  $(`scan${player + 1}`).addEventListener("click", () => match?.scan(player).catch((error) => match.fail(error)));
  $(`self${player + 1}`).addEventListener("change", () => match?.settle(player).catch(() => {}));
}

hand(0);
hand(1);
$("restart").addEventListener("click", start);
$("audit").addEventListener("click", () => match && (match.wanted = true));
$("map").addEventListener("change", start);
$("sight").addEventListener("change", start);
start();
