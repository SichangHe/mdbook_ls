/** Runs in the Slidev page: marks the editor's cursor and reports clicks; see `docs/mdlp.md`. */
import { createHotContext } from "/@vite/client";
import { letters, transfer } from "/@mdlp/match.js";

const hot = createHotContext("/@mdlp/client.js");
const HIDDEN_STEP = ".slidev-vclick-hidden";
/** Last spot to mark, kept to mark it again after an edit redraws the slide. */
let shown = null;
let nTurn = 0;

const slideElement = (no) => document.querySelector(`#slideshow [data-slidev-no="${no}"]`);

/** Text nodes of a slide that a person can read, joined, with where each starts. */
function readText(root) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, (node) =>
    node.parentElement.closest("style, script, .katex-mathml, .slidev-code-copy, .slidev-icon-btn") ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT);
  const nodes = [];
  let text = "";
  while (walker.nextNode()) {
    nodes.push([text.length, walker.currentNode]);
    text += walker.currentNode.textContent;
  }
  return { text, nodes };
}

function removeMarker() {
  document.getElementById("mdlp-marker")?.remove();
}

function place(rect) {
  removeMarker();
  const marker = document.createElement("div");
  marker.id = "mdlp-marker";
  marker.style.cssText = `position:fixed;z-index:9999;pointer-events:none;width:2px;background:#e33;left:${rect.left}px;top:${rect.top}px;height:${rect.height}px`;
  document.body.append(marker);
  marker.animate([{ opacity: 1 }, { opacity: 0 }, { opacity: 1 }], { duration: 1000, iterations: 3 });
}

const nextFrame = () => new Promise(requestAnimationFrame);

async function reveal({ no, source, index }) {
  const turn = ++nTurn;
  // Slidev may still be starting
  for (let i = 0; i < 600 && !globalThis.__slidev__?.nav; i++) await nextFrame();
  const { nav } = globalThis.__slidev__ ?? {};
  if (!nav || turn !== nTurn) return;
  if (nav.currentSlideNo !== no) {
    removeMarker();
    await nav.go(no);
  }
  for (let i = 0; i < 60 && !slideElement(no)?.textContent.trim(); i++) await nextFrame();
  const slide = slideElement(no);
  if (!slide || turn !== nTurn) return;
  const { text, nodes } = readText(slide);
  const at = transfer(letters(source, true), letters(text, false), index);
  const found = at === null ? null : nodes.findLast(([start]) => start <= at);
  if (!found) return removeMarker();
  // step through clicks until the element the cursor is in appears
  while (found[1].parentElement?.closest(HIDDEN_STEP) && nav.clicks < nav.clicksTotal && turn === nTurn) {
    await nav.next();
    await nextFrame();
  }
  if (turn !== nTurn) return;
  const range = document.createRange();
  range.setStart(found[1], Math.min(at - found[0], found[1].length));
  const rect = range.getClientRects()[0] ?? found[1].parentElement?.getBoundingClientRect();
  if (rect?.height) place(rect);
}

hot.on("mdlp:reveal", (spot) => {
  shown = spot;
  // the editor answering a click must not bring back a slide the viewer has left
  if (!spot.isClick || globalThis.__slidev__?.nav.currentSlideNo === spot.no) reveal(spot);
});
hot.on("vite:afterUpdate", ({ updates }) => {
  // UnoCSS keeps sending these on some pages, though nothing changed
  if (updates.every(({ path }) => path.includes("/__uno"))) return;
  hot.send("mdlp:loaded", {});
  for (const element of moved) element.style.translate = "";
  moved.clear();
  setTimeout(() => shown && reveal(shown), 50);
});
addEventListener("resize", () => shown && reveal(shown));

/** Elements shown away from where the source puts them. */
const moved = new Set();
let isDragged = false;

/** Box of `element` in the slide's own pixels, which do not depend on the window. */
function slideBox(element, slide) {
  const outer = slide.getBoundingClientRect(), r = element.getBoundingClientRect();
  const scale = outer.width / slide.offsetWidth;
  const [x, y, width, height] = [r.left - outer.left, r.top - outer.top, r.width, r.height].map((n) => Math.round(n / scale));
  return { x, y, width, height, scale };
}

// 🧑 "I can drag elements in slide dev output. ... Give some sort of position"
addEventListener("pointerdown", (event) => {
  isDragged = false;
  const slide = event.target.closest?.("#slideshow [data-slidev-no]");
  if (!slide || !event.altKey || event.button !== 0) return;
  let element = event.target;
  while (element !== slide && getComputedStyle(element).display === "inline" && element.tagName !== "IMG") element = element.parentElement;
  if (element === slide) return;
  event.preventDefault();
  const from = slideBox(element, slide);
  const [x0, y0] = (element.style.translate || "0px 0px").split(" ").map(parseFloat);
  const drag = new AbortController();
  const on = (type, handle) => addEventListener(type, handle, { signal: drag.signal, capture: true });
  on("dragstart", (e) => e.preventDefault());
  on("pointermove", (e) => {
    const dx = e.clientX - event.clientX, dy = e.clientY - event.clientY;
    if (!isDragged && Math.hypot(dx, dy) < 5) return;
    isDragged = true;
    removeMarker();
    element.style.translate = `${x0 + dx / from.scale}px ${y0 + dy / from.scale}px`;
  });
  on("pointercancel", () => drag.abort());
  on("pointerup", () => {
    drag.abort();
    if (!isDragged) return;
    moved.add(element);
    const { text, nodes } = readText(slide);
    const index = nodes.find(([, n]) => element.contains(n))?.[0] ?? null;
    const label = element.textContent.trim().replace(/\s+/g, " ").slice(0, 60) || element.getAttribute("src") || "";
    // where the source puts it, also after several drags
    const source = { ...from, x: Math.round(from.x - x0), y: Math.round(from.y - y0) };
    hot.send("mdlp:move", { no: +slide.dataset.slidevNo, text, index, what: `<${element.tagName.toLowerCase()}> "${label}"`, from: source, to: slideBox(element, slide), slide: [slide.offsetWidth, slide.offsetHeight] });
  });
}, true);

hot.on("mdlp:moved", async (text) => {
  const isCopied = await navigator.clipboard.writeText(text).then(() => true, () => false);
  document.getElementById("mdlp-note")?.remove();
  const note = document.createElement("div");
  note.id = "mdlp-note";
  note.style.cssText = "position:fixed;z-index:9999;left:1em;bottom:1em;max-width:90vw;padding:.5em .8em;background:#222;color:#fff;font:13px sans-serif;user-select:text";
  note.textContent = `${isCopied ? "Copied" : "Copy this"} for an agent: ${text}`;
  document.body.append(note);
  if (isCopied) setTimeout(() => note.remove(), 6000);
});

addEventListener("click", (event) => {
  if (isDragged) {
    isDragged = false;
    event.preventDefault();
    event.stopPropagation();
    return;
  }
  const slide = event.target.closest?.("#slideshow [data-slidev-no]");
  if (!slide || event.button !== 0 || !getSelection().isCollapsed) return;
  // links and controls keep working; Alt+click goes to their source
  if (event.target.closest("a, button, input, select, textarea, video, [contenteditable]") && !event.altKey) return;
  const caret = document.caretPositionFromPoint?.(event.clientX, event.clientY);
  const range = caret ? null : document.caretRangeFromPoint?.(event.clientX, event.clientY);
  const node = caret?.offsetNode ?? range?.startContainer;
  const { text, nodes } = readText(slide);
  const found = nodes.find(([, n]) => n === node) ?? nodes.find(([, n]) => event.target.contains(n));
  if (found) {
    event.preventDefault();
    const offset = found[1] === node ? (caret?.offset ?? range.startOffset) : 0;
    hot.send("mdlp:click", { no: +slide.dataset.slidevNo, text, index: found[0] + offset });
  }
}, true);

hot.send("mdlp:ready", {});
