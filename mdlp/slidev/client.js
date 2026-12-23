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
hot.on("vite:afterUpdate", () => setTimeout(() => shown && reveal(shown), 50));
addEventListener("resize", () => shown && reveal(shown));

addEventListener("click", (event) => {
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
