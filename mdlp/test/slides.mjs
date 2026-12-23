/** End-to-end test of Slidev decks with real Neovim, mdlp, Slidev and Chrome.
 * Usage: node mdlp/test/slides.mjs [SLIDES.md]; another deck only gets the word checks, unedited.
 * Needs `npm install` in `mdlp/test` and `mdlp/test/deck`; the test deck's file is restored after. */
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { chromium } from "playwright-core";
import { CHROME, check, finish, startNvim, waitFor } from "./nvim.mjs";

const deck = path.join(import.meta.dirname, "deck");
const file = process.argv[2] ? path.resolve(process.argv[2]) : path.join(deck, "slides.md");
const source = fs.readFileSync(file, "utf8");
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "mdlp-slides-"));
const { lua, run, cursor, move, kill } = await startNvim(tmp, file);
let browser = null, summary = "stopped early";

const at = (text, word) => {
  const before = text.slice(0, text.indexOf(word)).split("\n");
  return { line: before.length, column: Buffer.byteLength(before.at(-1)) };
};

try {
  run(`vim.cmd("MdlpPreview")`);
  const url = await waitFor(() => lua("vim.g.mdlp_url"), 20000);
  browser = await chromium.launch({ executablePath: CHROME, args: ["--no-sandbox"] });
  const page = await browser.newPage({ viewport: { width: 1200, height: 700 } });
  page.setDefaultTimeout(20000);
  page.on("pageerror", (e) => check(false, `page error: ${e.message}`));
  await page.goto(url);
  await page.waitForFunction(() => document.querySelector("#slideshow")?.innerText.trim());

  /** Visible text after the marker, by the browser's own hit testing. */
  const afterMarker = () => page.evaluate(() => {
    const r = document.getElementById("mdlp-marker")?.getBoundingClientRect();
    const c = r && document.caretPositionFromPoint(r.left + 1, r.top + r.height / 2);
    return c?.offsetNode?.textContent.slice(c.offset, c.offset + 30) ?? null;
  });
  if (process.argv[2]) {
    // words shown once, in order: moving to each from the editor, then clicking the same spot
    const text = source.replace(/<!--[\s\S]*?-->|<\/?[a-zA-Z][^<>]*>|^---\n[\s\S]*?\n---$/gm, (hidden) => hidden.replace(/[^\n]/g, " "));
    const words = [...new Set(text.match(/(?<![\w"'./=-])[A-Za-z]{5,}(?![\w"'/=-])/g))].filter((w) => source.split(w).length === 2);
    const samples = words.filter((_, i) => i % Math.ceil(words.length / 40) === 0);
    // the page stays where the viewer goes, also on the presenter page
    const first = at(source, samples[0]);
    move(first.line, first.column + 2);
    await waitFor(async () => (await afterMarker())?.startsWith(samples[0].slice(2)), 4000);
    await page.evaluate(() => __slidev__.nav.go(5));
    await new Promise((done) => setTimeout(done, 1500));
    check(await page.evaluate(() => __slidev__.nav.currentSlideNo) === 5, "the page left the slide the viewer went to");
    let nForward = 0, nReverse = 0;
    for (const word of samples) {
      const { line, column } = at(source, word);
      run(`require("mdlp").sync = true`);
      move(line, column + 2);
      const ok = await waitFor(async () => (await afterMarker())?.startsWith(word.slice(2)), 1500);
      if (!ok) { console.log(`  cursor on "${word}" (line ${line}): ${page.url()} shows "${await afterMarker()}"`); continue; }
      nForward++;
      const r = await page.evaluate(() => document.getElementById("mdlp-marker").getBoundingClientRect().toJSON());
      run(`require("mdlp").sync = false; vim.api.nvim_win_set_cursor(0, {1, 0})`);
      await page.keyboard.down("Alt");
      await page.mouse.click(r.left + 1, r.top + r.height / 2);
      await page.keyboard.up("Alt");
      if (await waitFor(() => { const c = cursor(); return c[0] === line && c[1] === column + 2; }, 1000)) nReverse++;
      else console.log(`  click in "${word}" at ${line}:${column + 2} went to ${cursor()}`);
    }
    if (process.env.MDLP_SHOT) await page.screenshot({ path: process.env.MDLP_SHOT });
    await browser.close();
    kill();
    check(nForward === samples.length && nReverse === samples.length, "not every word is exact");
    finish(`${samples.length} words: ${nForward} exact from the editor, ${nReverse} exact from clicks`);
  }
  const words = [["walrus", 1], ["zebra", 1], ["giraffe", 2], ["penguin", 2], ["octopus", 2], ["kangaroo", 2], ["flamingo", 3], ["armadillo", 3], ["crocodile", 3]];
  for (const [word, no] of words) {
    const { line, column } = at(source, word);
    move(line, column + 2);
    const ok = await waitFor(async () => (await afterMarker())?.startsWith(word.slice(2)) && new URL(page.url()).pathname === `/${no}`, 4000);
    check(ok, `cursor on "${word}": ${page.url()} shows "${await afterMarker()}"`);
  }
  for (const [word, no] of words.toReversed()) {
    await page.evaluate((no) => __slidev__.nav.go(no, 9), no);
    const spot = await waitFor(() => page.evaluate(([word, no]) => {
      const slide = document.querySelector(`#slideshow [data-slidev-no="${no}"]`);
      const walker = slide && document.createTreeWalker(slide, NodeFilter.SHOW_TEXT);
      while (walker?.nextNode()) {
        const i = walker.currentNode.textContent.indexOf(word);
        if (i < 0) continue;
        const range = document.createRange();
        range.setStart(walker.currentNode, i + 2);
        range.setEnd(walker.currentNode, i + 3);
        const r = range.getBoundingClientRect();
        const x = r.left + 1, y = r.top + r.height / 2;
        // ready once the slide has stopped moving
        const c = document.caretPositionFromPoint(x, y);
        return c?.offsetNode === walker.currentNode && slide.getAnimations({ subtree: true }).length === 0 ? [x, y] : null;
      }
      return null;
    }, [word, no]), 4000);
    if (!spot) { check(false, `"${word}" is not on slide ${no}`); continue; }
    if (word === "kangaroo") await page.keyboard.down("Alt");
    await page.mouse.click(...spot);
    if (word === "kangaroo") await page.keyboard.up("Alt");
    const { line, column } = at(source, word);
    check(await waitFor(() => { const c = cursor(); return c[0] === line && c[1] === column + 2; }, 2000), `click in "${word}" at ${line}:${column + 2} went to ${cursor()}`);
  }

  // dragging: the element follows the mouse, and its new place is copied
  await page.evaluate(() => __slidev__.nav.go(1));
  const boxOf = () => page.evaluate(() => {
    const p = [...document.querySelectorAll('#slideshow [data-slidev-no="1"] p')].find((p) => p.textContent.includes("zebra"));
    return p?.checkVisibility() ? p.getBoundingClientRect().toJSON() : null;
  });
  await waitFor(boxOf, 4000);
  await new Promise((done) => setTimeout(done, 600));
  const box = await boxOf(), cursor0 = `${cursor()}`;
  await page.keyboard.down("Alt");
  await page.mouse.move(box.left + 20, box.top + 8);
  await page.mouse.down();
  await page.mouse.move(box.left + 60, box.top + 30, { steps: 3 });
  await page.mouse.move(box.left + 120, box.top + 58, { steps: 3 });
  await page.mouse.up();
  await page.keyboard.up("Alt");
  const note = await waitFor(() => page.evaluate(() => document.getElementById("mdlp-note")?.textContent), 3000);
  const movedBox = await boxOf(), scale = await page.evaluate(() => { const s = document.querySelector("#slideshow [data-slidev-no]"); return s.getBoundingClientRect().width / s.offsetWidth; });
  const places = note?.match(/slides\.md line 8 \(slide 1\), move <p> "Opening words zebra.*from x=(\d+) y=(\d+) to x=(\d+) y=(\d+)/)?.slice(1).map(Number);
  check(Math.abs(movedBox.left - box.left - 100) < 2 && Math.abs(movedBox.top - box.top - 50) < 2, `drag moved to ${movedBox.left},${movedBox.top}`);
  check(places && Math.abs((places[2] - places[0]) * scale - 100) < 3 && Math.abs((places[3] - places[1]) * scale - 50) < 3, `drag note: ${note}`);
  check(`${cursor()}` === cursor0, "a drag also clicked");

  // typing, without saving
  const { line } = at(source, "zebra");
  move(line, 0);
  await waitFor(() => new URL(page.url()).pathname === "/1", 4000);
  const delays = [];
  for (let i = 0; i < 10; i++) {
    const t0 = Date.now();
    run(`vim.api.nvim_buf_set_lines(0, ${line - 1}, ${line}, false, {"typed${i} words zebra with *emphasis walrus*"})`);
    const shown = await waitFor(() => page.evaluate((w) => document.querySelector("#slideshow").innerText.includes(w), `typed${i}`), 4000);
    check(shown, `edit ${i} not shown`);
    delays.push(Date.now() - t0);
  }
  delays.sort((a, b) => a - b);
  check(fs.readFileSync(file, "utf8") === source, "the preview needed a save");
  check(Math.abs((await boxOf()).left - box.left) < 2, "a dragged element stays moved after an edit");

  // an edit right after another that redraws every slide
  for (const gap of [6, 12, 25]) {
    const lines = source.split("\n");
    run(`vim.api.nvim_buf_set_lines(0, 1, 2, false, {"theme: [default"})`);
    await new Promise((done) => setTimeout(done, 1000));
    run(`vim.api.nvim_buf_set_lines(0, 1, 2, false, {"${lines[1]}"}); vim.defer_fn(function() vim.api.nvim_buf_set_lines(0, ${line - 1}, ${line}, false, {"after${gap}ms words zebra with *emphasis walrus*"}) end, ${gap})`);
    check(await waitFor(() => page.evaluate((w) => document.querySelector("#slideshow").innerText.includes(w), `after${gap}ms`), 3000), `edit ${gap} ms after another not shown`);
  }

  // a slide in another file, both ways
  const other = path.join(deck, "pages/more.md"), otherText = fs.readFileSync(other, "utf8");
  run(`vim.cmd("edit! ${other}")`);
  const place = at(otherText, "chameleon");
  move(place.line, place.column + 2);
  check(await waitFor(async () => (await afterMarker())?.startsWith("ameleon"), 4000), `cursor in an imported file: ${page.url()} shows "${await afterMarker()}"`);
  // a new slide appears without a restart
  run(`vim.cmd("buffer ${file}"); vim.api.nvim_buf_set_lines(0, -1, -1, false, {"", "---", "", "# Added wombat"})`);
  move(lua("vim.api.nvim_buf_line_count(0)"), 8);
  check(await waitFor(async () => (await afterMarker())?.startsWith("wombat"), 6000), `a new slide: ${page.url()} shows "${await afterMarker()}"`);
  // a setting Slidev reads only at startup waits for a save
  let n_loads = 0;
  page.on("load", () => n_loads++);
  run(`vim.api.nvim_buf_set_lines(0, 2, 2, false, {"routerMode: hash"})`);
  await new Promise((done) => setTimeout(done, 2000));
  check(n_loads === 0, `an unsaved setting restarted Slidev ${n_loads} times`);
  run(`vim.cmd("silent write")`);
  check(await waitFor(async () => n_loads > 0 && fetch(url).then((r) => r.ok, () => false), 10000), "a saved setting did not restart Slidev");
  await page.waitForFunction(() => document.querySelector("#slideshow")?.innerText.trim());
  await page.waitForLoadState("networkidle");
  const post = (origin) => fetch(new URL("/__slidev/slides/1.json", url), { method: "POST", headers: { origin, "content-type": "text/plain" }, body: "{}" }).then((r) => r.status);
  check(await post("http://evil.example") === 403, "another website can change slides");
  run(`vim.cmd("MdlpStop")`);
  check(await waitFor(() => fetch(url).then(() => false, () => true), 3000), "Slidev still runs after :MdlpStop");
  summary = `${words.length} words each way; typing → slide: median ${delays[5]} ms, worst ${delays.at(-1)} ms`;
} catch (e) {
  check(false, e.message);
} finally {
  await browser?.close();
  kill();
  if (!process.argv[2]) fs.writeFileSync(file, source);
  fs.rmSync(tmp, { recursive: true, force: true });
}
finish(summary);
