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
  // an element the edit itself moved keeps its new place
  for (const [element, { inline, dragged }] of moved) if (element.style.translate === dragged) element.style.translate = inline;
  moved.clear();
  setTimeout(() => shown && reveal(shown), 50);
});
addEventListener("resize", () => shown && reveal(shown));

/** Elements shown away from where the source puts them: that place, `translate` in their
 * `style` before (`inline`) and after (`dragged`) dragging, and the `move` to tell an agent. */
const moved = new Map();
let isDragged = false;

/** Box of `element` in the slide's own pixels, which do not depend on the window. */
function slideBox(element, slide) {
  const outer = slide.getBoundingClientRect(), r = element.getBoundingClientRect();
  const scale = outer.width / slide.offsetWidth;
  const [x, y, width, height] = [r.left - outer.left, r.top - outer.top, r.width, r.height].map((n) => Math.round(n / scale));
  return { x, y, width, height, scale };
}

const isSlide = (component) => /__slidev_\d+\.md$/.test(component?.type.__file);

/** The component whose tag in the slide's Markdown draws `element`; null for Markdown itself, also
 * inside a tag, e.g. bullets in `<v-clicks>`, and for layouts. Uses Vue's development data: an
 * element's `ctx` is the component whose template has it; raw HTML in a template has none. */
function componentOf(element) {
  while (element && !element.__vnode) element = element.parentElement;
  let component = element?.__vnode.ctx;
  if (isSlide(component)) return null;
  while (component && !isSlide(component.vnode.ctx)) component = component.vnode.ctx;
  return component && !/\/layouts\//.test(component.type.__file) ? component : null;
}

/** Name of `component`, and which one of that name on the slide it is, from 0. */
function tagOf(component, slide) {
  const name = component.type.__file?.match(/([^/]+)\.\w+$/)?.[1];
  const same = new Set([...slide.querySelectorAll("*")].map(componentOf).filter((c) => c?.type === component.type));
  return name && { name, nth: [...same].indexOf(component) };
}

/** Name of the file `element` shows, or "". */
function fileOf(element) {
  const src = element.currentSrc || element.src || "";
  if (!/^https?:/.test(src)) return "";
  const name = new URL(src).pathname.split("/").at(-1);
  try {
    return decodeURIComponent(name);
  } catch {
    return name;
  }
}

/** The same for an element without text that the slide's own Markdown draws, e.g. an image. */
function plainTagOf(element, slide) {
  const isOwn = (el) => !componentOf(el) && (!el.__vnode || isSlide(el.__vnode.ctx));
  const same = [...slide.querySelectorAll(element.localName)].filter(isOwn), file = fileOf(element);
  return { name: element.localName, nth: same.indexOf(element), file, nthOfFile: same.filter((el) => fileOf(el) === file).indexOf(element) };
}

// 🧑 "I can drag elements in slide dev output. ... Give some sort of position"
addEventListener("pointerdown", (event) => {
  isDragged = false;
  const slide = event.target.closest?.("#slideshow [data-slidev-no]");
  if (!slide || !event.altKey || event.button !== 0) return;
  let element = event.target;
  while (element !== slide && getComputedStyle(element).display === "inline" && element.tagName !== "IMG") element = element.parentElement;
  if (element === slide) return;
  const component = componentOf(element);
  // a chart moves whole
  while (component && componentOf(element.parentElement) === component) element = element.parentElement;
  event.preventDefault();
  const from = slideBox(element, slide);
  const source = moved.get(element) ?? { x: from.x, y: from.y, inline: element.style.translate };
  const shownAt = element.style.translate;
  // the source may use `translate` itself, also in percent
  const [x0 = "0px", y0 = "0px"] = getComputedStyle(element).translate.match(/calc\(.*?\)|-?[\d.]+\S*/g) ?? [];
  const drag = new AbortController();
  const on = (type, handle) => addEventListener(type, handle, { signal: drag.signal, capture: true });
  on("dragstart", (e) => e.preventDefault());
  on("pointermove", (e) => {
    const dx = e.clientX - event.clientX, dy = e.clientY - event.clientY;
    if (!isDragged && Math.hypot(dx, dy) < 5) return;
    isDragged = true;
    removeMarker();
    element.style.translate = `calc(${x0} + ${dx / from.scale}px) calc(${y0} + ${dy / from.scale}px)`;
  });
  on("pointercancel", () => {
    drag.abort();
    element.style.translate = shownAt;
  });
  on("pointerup", () => {
    drag.abort();
    if (!isDragged) return;
    const { text, nodes } = readText(slide);
    const index = nodes.find(([, n]) => element.contains(n))?.[0] ?? null;
    const tag = component ? tagOf(component, slide) : index === null ? plainTagOf(element, slide) : null;
    const label = (element.innerText ?? element.textContent).trim().replace(/\s+/g, " ").slice(0, 60) || fileOf(element) || element.alt || "";
    const move = { no: +slide.dataset.slidevNo, text, index, tag, what: `<${tag?.name ?? element.tagName.toLowerCase()}> "${label}"`, from: { x: source.x, y: source.y }, to: slideBox(element, slide), slide: [slide.offsetWidth, slide.offsetHeight] };
    moved.set(element, { ...source, dragged: element.style.translate, move });
    hot.send("mdlp:move", Array.from(moved.values(), ({ move }) => move));
  });
}, true);

hot.on("mdlp:moved", async (text) => {
  const isCopied = await navigator.clipboard.writeText(text).then(() => true, () => false);
  document.getElementById("mdlp-note")?.remove();
  const note = document.createElement("div");
  note.id = "mdlp-note";
  note.style.cssText = "position:fixed;z-index:9999;left:1em;bottom:1em;max-width:90vw;padding:.5em .8em;background:#222;color:#fff;font:13px sans-serif;white-space:pre-line;user-select:text";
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
