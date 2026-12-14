// Opens the page in a real browser and checks that a match plays: turns pass, both pictures are drawn and
// differ, and messages cross. Build first: tools/web/build.sh
//
//   node web/showcase/check.mjs [--whole] [picture.png]     --whole plays the match to its end (some minutes)

import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { dirname, extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";

// Playwright is found as any installed package is, or through NODE_PATH where it is installed for every project.
const { chromium } = createRequire(import.meta.url)("playwright");

const root = dirname(fileURLToPath(import.meta.url));
const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };
const server = createServer(async (request, response) => {
  const path = normalize(new URL(request.url, "http://x").pathname).replace(/^\/+/, "") || "index.html";
  try {
    const body = await readFile(join(root, path));
    response.writeHead(200, { "content-type": types[extname(path)] ?? "application/octet-stream" });
    response.end(body);
  } catch {
    response.writeHead(404).end();
  }
});
await new Promise((ready) => server.listen(0, "127.0.0.1", ready));

const whole = process.argv.includes("--whole");
const picture = process.argv.slice(2).find((word) => !word.startsWith("--"));
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1800, height: 1000 } });
const faults = [];
page.on("console", (message) => message.type() === "error" && faults.push(message.text()));
page.on("pageerror", (error) => faults.push(String(error)));
await page.goto(`http://127.0.0.1:${server.address().port}/`);
await page.selectOption("#speed", "8");
const began = Date.now();
await page.waitForFunction(
  (whole) => (whole ? window.showcase?.over : window.showcase?.turn >= 150) || window.showcase?.error,
  whole,
  { timeout: whole ? 1500000 : 180000 },
);
if (whole) await page.waitForTimeout(500);
const seconds = (Date.now() - began) / 1000;

const seen = await page.evaluate(() => {
  const inked = (id) => {
    const canvas = document.getElementById(id);
    const pixels = canvas.getContext("2d").getImageData(0, 0, canvas.width - 232, canvas.height).data;
    let lit = 0;
    let sum = 0;
    for (let i = 0; i < pixels.length; i += 4) {
      if (pixels[i] + pixels[i + 1] + pixels[i + 2] > 60) lit += 1;
      sum = (sum + pixels[i] * 31 + pixels[i + 1] * 17 + pixels[i + 2]) % 1000003;
    }
    return { lit, sum };
  };
  const match = window.showcase;
  return {
    error: match.error,
    turn: match.turn,
    over: match.over,
    messages: match.messages,
    sent: match.sent,
    testMs: match.testMs,
    rows: document.querySelectorAll("#log li").length,
    views: [inked("view1"), inked("view2")],
  };
});
// The referee: an honest match is found honest, and a hacked client is named with the turn it began.
const verdict = async () => {
  await page.click("#audit");
  await page.waitForFunction(() => window.showcase.verdict || window.showcase.error, null, { timeout: 1500000 });
  return page.evaluate(() => ({ bytes: Array.from(window.showcase.verdict ?? []), text: document.getElementById("verdict").textContent }));
};
// A search of a machine's memory finds what it was shown and no more: nothing at first, since neither has seen
// the other.
const scanned = async (player) => {
  await page.evaluate(() => (window.showcase.scanned = null));
  await page.click(`#scan${player}`);
  await page.waitForFunction(() => window.showcase.scanned || window.showcase.error);
  return page.evaluate(() => window.showcase.scanned);
};
const early = await scanned(2);
const honest = await verdict();
if (picture) await page.screenshot({ path: picture });
await page.click("#restart");
await page.selectOption("#speed", "8");
await page.waitForFunction(() => window.showcase.turn >= 20);
await page.selectOption("#cheat", "1");
await page.waitForFunction(() => window.showcase.turn >= 60 && window.showcase.cheat === 1);
// The client that looks at the other base holds what it saw there, and the search finds it.
const peeked = await scanned(2);
if (picture) await page.screenshot({ path: picture.replace(/\.png$/, "-scan.png"), fullPage: true });
const hacked = await verdict();
const title = await page.textContent("#title2");
if (picture) await page.screenshot({ path: picture.replace(/\.png$/, "-hacked.png") });
await browser.close();
server.close();

const problems = [...faults];
if (seen.error) problems.push(seen.error);
if (seen.turn < 150) problems.push(`only ${seen.turn} turns`);
if (whole && !seen.over) problems.push("the match did not end");
if (honest.bytes[0] !== 0) problems.push(`an honest match was not found honest: ${honest.text}`);
if (hacked.bytes[0] !== 1 || hacked.bytes[1] !== 1) problems.push(`the hacked client was not named: ${hacked.text}`);
if (!title.includes("hacked")) problems.push("the page does not say which client is hacked");
if (early.things < 2 || early.found.length || early.held.length) problems.push(`a machine that has seen nothing holds something: ${JSON.stringify(early)}`);
if (early.bytes < 1000000) problems.push("the search did not take the whole memory");
if (!peeked.found.length || peeked.held.some((id) => !peeked.found.includes(id))) problems.push(`the search missed what a machine holds: ${JSON.stringify(peeked)}`);
if (seen.rows < 10) problems.push("the wire shows no messages");
if (seen.sent.some((bytes) => bytes < 100000)) problems.push("too little crossed the wire");
if (seen.views.some((view) => view.lit < 5000)) problems.push("a picture is blank");
if (seen.views[0].sum === seen.views[1].sum) problems.push("the two machines drew the same picture");
console.log(`${seen.turn} turns in ${seconds.toFixed(1)} s (${((seen.turn * 0.2) / seconds).toFixed(2)} of real speed), ` +
  `${seen.messages} messages, ${seen.sent.map((b) => (b / 1000).toFixed(0) + " kB").join(" and ")} sent, ` +
  `last sight test ${seen.testMs.map((ms) => ms.toFixed(0) + " ms").join(" and ")}`);
if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log(`memory search: an honest machine held ${early.found.length} of the other's ${early.things} things (${(early.bytes / 1e6).toFixed(1)} MB searched); one that peeked held ${peeked.found.length} of ${peeked.things}`);
console.log(honest.text);
console.log(hacked.text);
console.log("the page plays a match, and its referee tells an honest one from a hacked one");
