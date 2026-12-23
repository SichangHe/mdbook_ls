/** End-to-end test with real Neovim, mdlp and Chrome; prints failures and a summary.
 * Usage: node mdlp/test/e2e.mjs [FILE.md]; MDLP_BIN and MDLP_CHROME choose the programs. */
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { chromium } from "playwright-core";

const REPO = path.resolve(import.meta.dirname, "../..");
const BIN = process.env.MDLP_BIN ?? path.join(REPO, "target/debug/mdlp");
const CHROME = process.env.MDLP_CHROME ?? execFileSync("which", ["google-chrome"]).toString().trim();
const N_SAMPLES = 40;
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "mdlp-e2e-"));
const dir = path.join(tmp, "docs");
const sock = path.join(tmp, "nvim.sock");
fs.mkdirSync(dir);
fs.mkdirSync(path.join(tmp, ".git"));
const fixture = fs.readFileSync(path.join(REPO, "md_render/tests/fixture.md"), "utf8");
const filler = Array.from({ length: 300 }, (_, i) => `Paragraph uq${i}a *with uq${i}b* and\n[uq${i}c](other.md#second) é 中 uq${i}d.\n`).join("\n");
const file = path.join(dir, "main.md");
if (process.argv[2]) fs.copyFileSync(process.argv[2], file);
else fs.writeFileSync(file, `${fixture}\n${filler}`);
fs.writeFileSync(path.join(dir, "other.md"), "# Other\n\nfirst\n\n## Second\n\nsecond-section-text\n");
fs.copyFileSync(path.join(REPO, "mdlp/test/pixel.png"), path.join(dir, "image.png"));
fs.writeFileSync(path.join(tmp, "secret.txt"), "secret");

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
let n_failed = 0;
const check = (ok, what) => {
  if (ok) return;
  n_failed++;
  console.log("FAIL", what);
};
async function waitFor(probe, ms) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const value = await probe();
    if (value) return value;
    await sleep(5);
  }
  return null;
}

fs.writeFileSync(path.join(tmp, "init.lua"), `
vim.opt.rtp:prepend(${JSON.stringify(path.join(REPO, "editors/nvim"))})
vim.opt.swapfile = false
vim.ui.open = function(url) vim.g.mdlp_url = url; return {}, nil end
require("mdlp").setup({ cmd = { ${JSON.stringify(BIN)} } })
`);
const nvim = spawn("nvim", ["--headless", "--listen", sock, "-u", path.join(tmp, "init.lua"), file], { stdio: "ignore" });
const lua = (code) => JSON.parse(execFileSync("nvim", ["--server", sock, "--remote-expr", `json_encode(luaeval(${JSON.stringify(code)}))`]).toString() || "null");
const run = (code) => lua(`(function() ${code} end)()`);
let browser = null;

try {
  await waitFor(() => fs.existsSync(sock), 5000);
  check(lua("#vim.lsp.get_clients()") === 0, "mdlp started by itself");
  const source = fs.readFileSync(file, "utf8");
  const lines = source.split("\n");
  const startLine = Math.floor(lines.length * 0.8);
  run(`vim.api.nvim_win_set_cursor(0, {${startLine}, 0}); vim.cmd("MdlpPreview")`);
  const url = await waitFor(() => lua("vim.g.mdlp_url"), 5000);
  browser = await chromium.launch({ executablePath: CHROME, args: ["--no-sandbox"] });
  const page = await browser.newPage({ viewport: { width: 1000, height: 900 } });
  page.on("pageerror", (e) => check(false, `page error: ${e.message}`));
  page.setDefaultTimeout(3000);
  await page.goto(url);
  await page.waitForSelector("#marker");
  check(await page.evaluate(() => { const r = document.getElementById("marker").getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight; }), "opened away from the cursor");

  const cursor = () => lua("vim.api.nvim_win_get_cursor(0)");
  /** Text right after the marker, read back through the browser's own hit testing. */
  const afterMarker = () => page.evaluate(() => {
    const marker = document.getElementById("marker");
    if (!marker) return null;
    const r = marker.getBoundingClientRect();
    const c = document.caretPositionFromPoint(r.left + 1, r.top + r.height / 2);
    return c?.offsetNode?.textContent.slice(c.offset, c.offset + 40) ?? null;
  });
  // words that occur once in the source and once on the page
  const shown = await page.evaluate(() => document.querySelector("main").innerText);
  const words = [...new Set(source.match(/[A-Za-z][A-Za-z0-9]{3,}/g))].filter((w) => source.split(w).length === 2 && shown.split(w).length === 2);
  const samples = Array.from({ length: Math.min(N_SAMPLES, words.length) }, (_, i) => words[Math.floor((i * words.length) / Math.min(N_SAMPLES, words.length))]);
  const at = (word) => {
    const index = source.indexOf(word), before = source.slice(0, index).split("\n");
    return { line: before.length, column: Buffer.byteLength(before.at(-1)) };
  };

  let n_forward = 0;
  for (const word of samples) {
    const { line, column } = at(word);
    run(`vim.api.nvim_win_set_cursor(0, {${line}, ${column + 2}}); vim.api.nvim_exec_autocmds("CursorMoved", { buffer = 0 })`);
    if (await waitFor(async () => (await afterMarker())?.startsWith(word.slice(2)), 1000)) n_forward++;
    else console.log(`  cursor on "${word}" shows before "${await afterMarker()}"`);
  }
  check(n_forward === samples.length, `cursor → preview: ${n_forward}/${samples.length} exact`);

  let n_reverse = 0;
  run(`vim.cmd("MdlpSync off")`);
  for (const word of samples) {
    const spot = await page.evaluate((word) => {
      const walker = document.createTreeWalker(document.querySelector("main"), NodeFilter.SHOW_TEXT);
      while (walker.nextNode()) {
        const i = walker.currentNode.textContent.indexOf(word);
        if (i < 0) continue;
        walker.currentNode.parentElement.scrollIntoView({ block: "center" });
        const range = document.createRange();
        range.setStart(walker.currentNode, i + 2);
        range.setEnd(walker.currentNode, i + 3);
        const r = range.getBoundingClientRect();
        return [r.left + 1, r.top + r.height / 2, !!walker.currentNode.parentElement.closest("a, summary")];
      }
      return null;
    }, word);
    if (!spot) { console.log(`  "${word}" is split on the page`); continue; }
    if (spot[2]) await page.keyboard.down("Alt");
    await page.mouse.click(spot[0], spot[1]);
    if (spot[2]) await page.keyboard.up("Alt");
    const { line, column } = at(word);
    if (await waitFor(() => { const c = cursor(); return c[0] === line && c[1] === column + 2; }, 1000)) n_reverse++;
    else console.log(`  click in "${word}" at ${line}:${column + 2} went to ${cursor()}`);
  }
  check(n_reverse === samples.length, `click → editor: ${n_reverse}/${samples.length} exact`);

  // typing: from the editor's change to the changed page, without saving
  const delays = [];
  await page.evaluate(() => {
    globalThis.seen = {};
    new MutationObserver(() => {
      for (const [w] of document.querySelector("main").textContent.matchAll(/typed\d+/g)) seen[w] ??= Date.now();
    }).observe(document.querySelector("main"), { childList: true, subtree: true, characterData: true });
  });
  for (let i = 0; i < 20; i++) {
    const t0 = +run(`vim.api.nvim_buf_set_lines(0, 0, 0, false, {"typed${i} text", ""}); local s, us = vim.uv.gettimeofday(); return ("%.1f"):format(s * 1000 + us / 1000)`);
    const t1 = await waitFor(() => page.evaluate((w) => seen[w], `typed${i}`), 2000);
    if (t1) delays.push(t1 - t0);
  }
  delays.sort((a, b) => a - b);
  check(delays.length === 20, `${delays.length}/20 edits shown`);
  check(fs.readFileSync(file, "utf8") === source, "the preview needed a save");
  const incremental = await page.evaluate(() => document.querySelector("main").textContent);
  await page.reload();
  await page.waitForSelector("main > .block");
  check(incremental === await page.evaluate(() => document.querySelector("main").textContent), "edits leave another page than a reload");

  if (process.env.MDLP_SHOT) await page.screenshot({ path: process.env.MDLP_SHOT });
  if (!process.argv[2]) {
    await page.evaluate(() => document.querySelector('a[href="other.md#second"]').scrollIntoView({ block: "center" }));
    await page.hover('a[href="other.md#second"]');
    const popup = await page.waitForSelector("#popup", { timeout: 2000 }).catch(() => null);
    const text = await popup?.textContent() ?? "";
    check(text.includes("second-section-text") && !text.includes("first"), `popup shows "${text}"`);
    await page.click("summary");
    await page.hover('a[href="#footnote-note"]');
    check(await waitFor(async () => (await page.evaluate(() => document.getElementById("popup")?.textContent ?? "")).includes("The footnote text"), 2000), "no footnote popup");
    check(await page.evaluate(() => document.querySelector("main img").naturalWidth > 0), "image did not load");
    // a formula: click its last "i", which is `i` at the end of the display formula
    const glyph = page.locator("data[value*='sum'] .mord.mathnormal").last();
    await glyph.scrollIntoViewIfNeeded();
    const box = await glyph.boundingBox();
    await page.mouse.click(box.x + 1, box.y + box.height / 2);
    const want = run(`return vim.fn.search([[} i$\\|^\\\\sum_.* i$]], "nw")`);
    check(await waitFor(() => { const c = cursor(); return c[0] === want && c[1] === lua(`#vim.fn.getline(${want}) - 1`); }, 1000), `click in formula went to ${cursor()}, wanted the end of line ${want}`);
    run(`vim.cmd("MdlpSync on"); vim.cmd.edit("${dir}/other.md")`);
    check(await waitFor(() => page.url().includes("other.md"), 2000), "preview did not follow the editor to another file");
    run(`vim.cmd("bdelete")`);
  }
  const base = new URL(url).origin;
  const get = async (p, headers = {}) => (await fetch(base + p, { headers })).status;
  check(await get("/view/secret.txt") === 200, "project file is not served");
  check(await get("/view/.git/config") === 404, "hidden file is served");
  check(await get("/view/..%2f..%2fetc/passwd") === 404, "file outside the project is served");
  check(await get("/view/secret.txt", { Origin: "http://evil.example" }) === 403, "another website may read files");
  run(`vim.cmd("MdlpStop")`);
  check(await waitFor(() => fetch(base).then(() => false, () => true), 3000), "mdlp still runs after :MdlpStop");
  console.log(`${n_failed} failed; ${samples.length} words each way; typing → page: median ${delays[10]?.toFixed(0)} ms, worst ${delays.at(-1)?.toFixed(0)} ms`);
} finally {
  await browser?.close();
  nvim.kill("SIGKILL");
  fs.rmSync(tmp, { recursive: true, force: true });
}
process.exit(n_failed ? 1 : 0);
