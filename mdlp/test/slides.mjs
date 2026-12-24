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
const pictures = path.join(deck, "public");
fs.mkdirSync(pictures, { recursive: true });
for (const name of ["dot", "ring"]) fs.writeFileSync(path.join(pictures, `${name}.svg`), '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><rect width="24" height="24" fill="teal"/></svg>');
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
  /** Alt+drags from `x`, `y` and returns the note shown. */
  const drag = async (x, y, dx, dy) => {
    await page.evaluate(() => document.getElementById("mdlp-note")?.remove());
    await page.keyboard.down("Alt");
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + dx / 2, y + dy / 2, { steps: 3 });
    await page.mouse.move(x + dx, y + dy, { steps: 3 });
    await page.mouse.up();
    await page.keyboard.up("Alt");
    return waitFor(() => page.evaluate(() => document.getElementById("mdlp-note")?.textContent), 3000);
  };
  const note = await drag(box.left + 20, box.top + 8, 100, 50);
  const movedBox = await boxOf(), scale = await page.evaluate(() => { const s = document.querySelector("#slideshow [data-slidev-no]"); return s.getBoundingClientRect().width / s.offsetWidth; });
  const places = note?.match(/slides\.md line 8 \(slide 1\), move <p> "Opening words zebra.*from x=(\d+) y=(\d+) to x=(\d+) y=(\d+)/)?.slice(1).map(Number);
  check(Math.abs(movedBox.left - box.left - 100) < 2 && Math.abs(movedBox.top - box.top - 50) < 2, `drag moved to ${movedBox.left},${movedBox.top}`);
  check(places && Math.abs((places[2] - places[0]) * scale - 100) < 3 && Math.abs((places[3] - places[1]) * scale - 50) < 3, `drag note: ${note}`);
  check(`${cursor()}` === cursor0, "a drag also clicked");

  // a component's drawing moves whole, dragged by a part of it
  const chartBox = (part = "") => page.evaluate((part) => document.querySelectorAll(`#slideshow .chart ${part}`)[part ? 5 : 1].getBoundingClientRect().toJSON(), part);
  const chart0 = await chartBox(), tick = await chartBox(".tick");
  await page.keyboard.down("Alt");
  await page.mouse.move(tick.left + 3, tick.top + 3);
  await page.mouse.down();
  await page.mouse.move(tick.left + 40, tick.top + 40, { steps: 3 });
  const isDragged = (await chartBox()).left > chart0.left + 30;
  await page.evaluate(() => dispatchEvent(new PointerEvent("pointercancel")));
  check(isDragged && Math.abs((await chartBox()).left - chart0.left) < 2, "a drag the browser cancels leaves the element moved");
  await page.mouse.up();
  await page.keyboard.up("Alt");
  const chartNote = await drag(tick.left + 3, tick.top + 3, 50, 30);
  const chart1 = await chartBox();
  check(Math.abs(chart1.left - chart0.left - 50) < 2 && Math.abs(chart1.top - chart0.top - 30) < 2, `dragging a chart moved it to ${chart1.left},${chart1.top} from ${chart0.left},${chart0.top}`);
  check(/slides\.md line 14 \(slide 1\), move <BarChart> "tiger 2" from/.test(chartNote), `chart note: ${chartNote}`);
  const noteLines = chartNote?.split("\n") ?? [];
  check(noteLines.length === 2 && noteLines[0].includes("Opening words zebra"), `the note lacks the drag before: ${chartNote}`);

  // an agent edits the file while it is open in the editor; then the element is dragged again
  const noteAt = (note) => note?.match(/from x=(-?\d+) y=(-?\d+)/)?.slice(1).map(Number);
  for (const css of ["<style>\np { translate: 30px 10% }\n</style>", '<p style="translate: 30px 10%">Opening words zebra</p>']) {
    const isInline = css.startsWith("<p");
    const text = isInline ? source.replace(/^Opening words.*$/m, css) : source.replace("2]]\" />\n", `2]]" />\n\n${css}\n`);
    fs.writeFileSync(file, text);
    const isMoved = async () => { const b = await boxOf(); return b && Math.abs(b.left - box.left - 30 * scale) < 2 ? b : null; };
    const placed = await waitFor(isMoved, 3000);
    check(placed, `${css} saved by another program not shown`);
    check(lua("table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), '\\n')") === text.trimEnd(), "the editor has other text than the file");
    if (!placed) continue;
    await new Promise((done) => setTimeout(done, 200));
    const again = await drag(placed.left + 20, placed.top + 8, 60, 40), b = await boxOf();
    check(Math.abs(b.left - placed.left - 60) < 2 && Math.abs(b.top - placed.top - 40) < 2, `second drag moved by ${b.left - placed.left},${b.top - placed.top}`);
    check(Math.abs(noteAt(again)?.[0] - places[0] - 30) < 2, `second drag note: ${again}`);
  }
  // images have no text: their own lines are named, not the slide's
  const images = ["<!-- ![](/dot.svg) -->", "", "![first](/dot.svg)", "", '<img src="/ring.svg">', "", "Not drawn: `<img>`", "", '<img', '  src="/dot.svg">', "", `<img :src="'/ring' + '.svg'">`, "", "<img v-for=\"i in 2\" :src=\"'/ri' + 'ng.svg'\">"];
  // the slide shows its left column first, whatever the source's order
  const swapped = ["::right::", "", "![](/dot.svg)", "", "::default::", "", "![](/ring.svg)", ""].join("\n");
  const drawnAt = [2, 4, 8];
  const imageText = source.replace("2]]\" />\n", `2]]" />\n\n${images.join("\n")}\n`).replace(/# Second slide[^]*?hedgehog -->\n/, `${swapped}\n<!-- speaker note hedgehog -->\n`), firstLine = at(imageText, images[0]).line;
  fs.writeFileSync(file, imageText);
  const imageBox = (n, no = 1) => page.evaluate(([n, no]) => {
    const img = document.querySelectorAll(`#slideshow [data-slidev-no="${no}"] img`)[n];
    return img?.naturalWidth && img.checkVisibility() ? img.getBoundingClientRect().toJSON() : null;
  }, [n, no]);
  check(await waitFor(() => imageBox(3), 4000), "images not shown");
  await new Promise((done) => setTimeout(done, 300));
  for (const [n, offset] of drawnAt.entries()) {
    const b = await imageBox(n), text = await drag(b.left + 5, b.top + 5, 200 + 40 * n, 0);
    check(text?.split("\n").at(-1).includes(`slides.md line ${firstLine + offset} (slide 1), move <img>`), `image ${n} note, wanted line ${firstLine + offset}: ${text}`);
  }
  await page.evaluate(() => __slidev__.nav.go(2));
  await waitFor(() => imageBox(1, 2), 4000);
  await new Promise((done) => setTimeout(done, 600));
  for (const [n, name] of ["ring", "dot"].entries()) {
    const b = await imageBox(n, 2), text = await drag(b.left + 5, b.top + 5, 30, 90);
    const wanted = imageText.split("\n").lastIndexOf(`![](/${name}.svg)`) + 1;
    check(text?.split("\n").at(-1).includes(`slides.md line ${wanted} (slide 2), move <img> "${name}.svg"`), `swapped ${name} note, wanted line ${wanted}: ${text}`);
  }
  await page.evaluate(() => __slidev__.nav.go(1));
  fs.writeFileSync(file, source);
  // else the editor still has the images' text, and asks before it writes
  check(await waitFor(() => page.evaluate(() => !document.querySelector('#slideshow [data-slidev-no="1"] img')), 3000), "images removed from the file still shown");
  check(await waitFor(async () => Math.abs((await boxOf())?.left - box.left) < 2, 3000), "the original text saved again not shown");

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
  fs.rmSync(pictures, { recursive: true, force: true });
}
finish(summary);
