/** End-to-end test with real Neovim, mdlp and Chrome; prints failures and a summary.
 * Usage: node mdlp/test/e2e.mjs [FILE.md]; MDLP_BIN and MDLP_CHROME choose the programs. */
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { chromium } from "playwright-core";
import { CHROME, REPO, check, finish, startNvim, waitFor } from "./nvim.mjs";

const N_SAMPLES = 40;
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "mdlp-e2e-"));
const dir = path.join(tmp, "docs");
fs.mkdirSync(dir);
fs.mkdirSync(path.join(tmp, ".git"));
fs.writeFileSync(path.join(tmp, ".git/config"), "hidden");
const fixture = fs.readFileSync(path.join(REPO, "md_render/tests/fixture.md"), "utf8");
const filler = Array.from({ length: 300 }, (_, i) => `Paragraph uq${i}a *with uq${i}b* and\n[uq${i}c](other.md#second) é 中 uq${i}d.\n`).join("\n");
const file = path.join(dir, "main.md");
if (process.argv[2]) fs.copyFileSync(process.argv[2], file);
else fs.writeFileSync(file, `${fixture}\n${filler}`);
fs.writeFileSync(path.join(dir, "other.md"), "# Other\n\nfirst\n\n## Second\n\nsecond-section-text\n");
fs.writeFileSync(path.join(dir, "image.png"), Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC", "base64"));
fs.writeFileSync(path.join(dir, "ran.js"), "parent.ran = true;");
fs.writeFileSync(path.join(dir, "frame.md"), '[to other](other.md)\n\n<iframe srcdoc="<script src=/view/ran.js></script><p>framed</p>"></iframe>\n');
const code = Array.from({ length: 120 }, (_, i) => i % 3 === 2 ? "" : i % 3 ? `    return ${i}` : `def f${i}():`);
fs.writeFileSync(path.join(dir, "code.md"), ["# Code", "", "```python", ...code, "```", ""].join("\n"));
fs.symlinkSync("../.git", path.join(dir, "plain"));
fs.writeFileSync(path.join(tmp, "secret.txt"), "secret");

const { lua, run, cursor, move, kill } = await startNvim(tmp, file);
let browser = null, summary = "stopped early";

try {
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
    move(line, column + 2);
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
    check(await waitFor(() => page.url().includes("main.md"), 2000), "preview did not come back with the editor");
  }
  const base = new URL(url).origin;
  fs.writeFileSync(path.join(dir, "broken.md"), '<pre><code class="language-">unfinished</code></pre>\n\nafter-code');
  await page.goto(base + "/view/docs/broken.md");
  check(await waitFor(() => page.locator("main").textContent().then(t => t.includes("after-code")), 2000), "empty language stops rendering");
  await page.goto(`${base}/view/docs/frame.md`);
  await page.frameLocator("iframe").getByText("framed").waitFor();
  await new Promise((done) => setTimeout(done, 300));
  check(!await page.evaluate(() => globalThis.ran), "a script in a document ran");
  await page.click("text=to other");
  await page.waitForSelector("text=second-section-text");
  await new Promise((done) => setTimeout(done, 500));
  check(page.url().endsWith("other.md"), `following a link went back to ${page.url()}`);
  await page.goto(`${base}/view/docs/none.md`);
  check(await waitFor(() => page.evaluate(() => document.getElementById("status").textContent === "no such file"), 2000), "a missing file is not reported");
  check((await (await fetch(`${base}/view/docs`)).text()).includes("is a folder"), "a folder is not reported");
  // the marker is on the cursor's line at both ends of each line of code, empty ones too
  run(`vim.cmd("MdlpSync on"); vim.cmd.edit("${dir}/code.md")`);
  await waitFor(() => page.url().endsWith("code.md"), 2000);
  await page.waitForSelector(".hljs-keyword");
  const missed = [];
  for (let i = 0; i < code.length; i += 1) {
    for (const column of new Set([0, code[i].length])) {
      move(i + 4, column);
      const isOn = await waitFor(() => page.evaluate((i) => {
        const marker = document.getElementById("marker")?.getBoundingClientRect(), el = document.querySelector("pre > code");
        const style = getComputedStyle(el), lineHeight = (el.getBoundingClientRect().height - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom)) / 120;
        const top = el.getBoundingClientRect().top + parseFloat(style.paddingTop);
        return marker && Math.floor((marker.top + marker.height / 2 - top) / lineHeight) === i && marker.top >= 0 && marker.bottom <= innerHeight;
      }, i), 500);
      if (!isOn) missed.push(`${i}:${column}`);
    }
  }
  check(!missed.length, `cursor in code is off at ${missed.length} places: ${missed.slice(0, 8)}`);
  // a new note, named only after its filetype is set
  run(`vim.g.mdlp_url = nil; vim.cmd("enew"); vim.bo.filetype = "markdown"; vim.api.nvim_buf_set_lines(0, 0, -1, false, {"newnote"}); vim.cmd("silent write ${dir}/new.md"); vim.cmd("MdlpPreview")`);
  check((await waitFor(() => lua("vim.g.mdlp_url"), 3000))?.endsWith("new.md"), "no preview of a new note");
  const get = async (p, headers = {}) => (await fetch(base + p, { headers })).status;
  check(await get("/view/secret.txt") === 200, "project file is not served");
  check(await get("/view/.git/config") === 404, "hidden file is served");
  check(await get("/view/docs/plain/config") === 404, "hidden file is served through a link");
  check(await get("/view/..%2f..%2fetc/passwd") === 404, "file outside the project is served");
  check(await get("/view/secret.txt", { Origin: "http://evil.example" }) === 403, "another website may read files");
  run(`vim.cmd("MdlpStop")`);
  check(await waitFor(() => fetch(base).then(() => false, () => true), 3000), "mdlp still runs after :MdlpStop");
  summary = `${samples.length} words each way; typing → page: median ${delays[10]?.toFixed(0)} ms, worst ${delays.at(-1)?.toFixed(0)} ms`;
} finally {
  await browser?.close();
  kill();
  fs.rmSync(tmp, { recursive: true, force: true });
}
finish(summary);
