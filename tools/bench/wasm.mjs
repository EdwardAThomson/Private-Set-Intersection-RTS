// Times one exchange in WebAssembly, as a browser would run it, on one core.
//
//   cargo build --release --target wasm32-unknown-unknown -p psi --example wasm_bench
//   node tools/bench/wasm.mjs [path to wasm_bench.wasm]

import { readFileSync } from "node:fs";

const path = process.argv[2] ?? "target/wasm32-unknown-unknown/release/examples/wasm_bench.wasm";
const { instance } = await WebAssembly.instantiate(readFileSync(path), {});
const wasm = instance.exports;
const ROUNDS = 5;

function fastest(run) {
  let best = Infinity;
  for (let i = 0; i < ROUNDS; i++) {
    const start = performance.now();
    run();
    best = Math.min(best, performance.now() - start);
  }
  return best;
}

const pad = (text, width) => String(text).padStart(width);
console.log(`milliseconds in WebAssembly on one core, fastest of ${ROUNDS}`);
console.log(["sender", "receiver", "seal", "blind", "answer", "open", "sender", "receiver"].map((h) => pad(h, 9)).join(" "));
for (const senders of [128]) {
  for (const receivers of [128, 256, 512, 1024]) {
    wasm.prepare(senders, receivers);
    const tags = fastest(wasm.tags);
    const blind = fastest(wasm.blind);
    const answer = fastest(wasm.answer);
    const finish = fastest(wasm.finish);
    const row = [senders, receivers, tags, blind, answer, finish, tags + answer, blind + finish];
    console.log(row.map((v, i) => pad(i < 2 ? v : v.toFixed(2), 9)).join(" "));
  }
}
