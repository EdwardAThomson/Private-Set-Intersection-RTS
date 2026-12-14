// One player's machine. It has its own memory, and nothing gets into it but the messages below: its own
// secrets at the start, and then the bytes the other machine sent.
//
// The page starts a third copy as the referee, which uses only the doors after `hack`: it is sent every
// message that crosses, what both players show at the end, and a machine's memory when the person asks for a
// search of it.

let wasm = null;

async function load() {
  const { instance } = await WebAssembly.instantiateStreaming(fetch("showcase.wasm"), {});
  wasm = instance.exports;
}

function put(bytes) {
  const at = wasm.buffer(bytes ? bytes.length : 0);
  if (bytes) new Uint8Array(wasm.memory.buffer, at, bytes.length).set(bytes);
}

// The bytes a call left, or its failure as an error.
function taken(count) {
  const bytes = new Uint8Array(wasm.memory.buffer, wasm.out(), wasm.out_length()).slice();
  if (count < 0) throw new Error(new TextDecoder().decode(bytes));
  return bytes;
}

const doors = {
  begin: (m) => (put(m.bytes), taken(wasm.begin(m.player, m.map, m.block, m.style, m.width, m.height))),
  meet: (m) => (put(m.bytes), taken(wasm.meet())),
  start: (m) => (put(m.bytes), taken(wasm.start_turn(m.bytes ? 1 : 0))),
  answer: (m) => (put(m.bytes), taken(wasm.answer())),
  see: (m) => (put(m.bytes), taken(wasm.see())),
  end: () => taken(wasm.end_turn()),
  concedes: (m) => (put(m.bytes), taken(wasm.concedes())),
  lost: () => new Uint8Array([wasm.lost()]),
  set: (m) => (wasm.set(m.state, m.scripted, m.follow), null),
  cost: (m) => (wasm.cost(m.ms, m.rate), null),
  input: (m) => (wasm.input(m.kind, m.a, m.b), null),
  draw: (m) => taken(wasm.draw(m.now)),
  reveal: () => taken(wasm.reveal()),
  hack: (m) => (wasm.hack(m.cheat), null),
  census: () => taken(wasm.census()),
  known: () => taken(wasm.known()),
  // The whole of this machine's memory, as it is at this moment.
  memory: () => new Uint8Array(wasm.memory.buffer).slice(),
  fresh: () => (wasm.referee_begin(), null),
  witness: (m) => (put(m.bytes), taken(wasm.witness()), null),
  scan: (m) => (put(m.bytes), taken(wasm.scan())),
  judge: (m) => (put(m.bytes), taken(wasm.judge(m.map, m.block))),
};

const ready = load();

onmessage = async ({ data }) => {
  try {
    await ready;
    const began = performance.now();
    const bytes = doors[data.op](data);
    const ms = performance.now() - began;
    postMessage({ id: data.id, bytes, ms }, bytes ? [bytes.buffer] : []);
  } catch (error) {
    postMessage({ id: data.id, error: String(error.message ?? error) });
  }
};
