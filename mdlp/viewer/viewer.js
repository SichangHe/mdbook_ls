/** Shows one Markdown document and keeps it in step with the editor; see `docs/mdlp.md`. */
const POPUP_DELAY_MS = 250;
const doc = location.pathname.replace(/^\/view\//, "");
const main = document.querySelector("main");
const status = document.getElementById("status");
const encoder = new TextEncoder();
const n_bytes = (text) => encoder.encode(text).length;
/** Source position that each block's `data-*` positions are relative to, by block element. */
const starts = new WeakMap();
/** Last cursor position from the editor. */
let cursor = null;
let isFirstReveal = true;

function makeBlock(html) {
  const block = document.createElement("div");
  block.className = "block";
  block.innerHTML = html;
  for (const code of block.querySelectorAll('pre code[class*="language-"]')) {
    // leaves the text, and so the line positions, as they are
    const language = code.className.match(/\blanguage-(\S+)/)?.[1];
    if (language && hljs.getLanguage(language)) hljs.highlightElement(code);
  }
  for (const link of block.querySelectorAll("a[href]")) {
    if (link.origin !== location.origin) link.target = "_blank";
  }
  return block;
}

function update({ from, nOld, nRemoved, html, starts: positions }) {
  // a new connection sends the whole document again
  if (nOld === 0) main.replaceChildren();
  for (let i = 0; i < nRemoved; i++) {
    main.children[from].remove();
  }
  const next = main.children[from] ?? null;
  for (const piece of html) main.insertBefore(makeBlock(piece), next);
  positions.forEach((start, i) => starts.set(main.children[i], start));
  document.title = main.querySelector("h1")?.textContent || decodeURIComponent(doc.split("/").pop());
  if (nOld === 0 && location.hash) {
    document.getElementById(decodeURIComponent(location.hash.slice(1)))?.scrollIntoView();
  } else if (cursor !== null) mark(cursor, false);
}

const blockOf = (element) => element.closest("main > .block");

/** Elements that know their source range, as [start, end, element]. */
function* ranges(root) {
  for (const el of root.querySelectorAll("[data-s], [data-l]")) {
    if (!el.getClientRects().length) continue;
    const start = starts.get(blockOf(el));
    if (el.dataset.s !== undefined) yield [start + +el.dataset.s, start + +el.dataset.e, el];
    else if (el.dataset.l) {
      const lines = el.dataset.l.split(",").map(Number);
      yield [start + lines[0], start + lines.at(-1), el];
    }
  }
}

/** The DOM position `n` UTF-16 units into the text of `el`. */
function textPosition(el, n) {
  const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  let node = null;
  while (walker.nextNode()) {
    node = walker.currentNode;
    // after a line break, the next text shows the place; this one has no box there
    if (n < node.length || (n === node.length && !node.data.endsWith("\n"))) return [node, n];
    n -= node.length;
  }
  return node && [node, node.length];
}

/** UTF-16 units in the longest prefix of `text` of at most `bytes` bytes. */
function unitsOf(text, bytes) {
  let units = 0;
  for (const c of text) {
    bytes -= n_bytes(c);
    if (bytes < 0) break;
    units += c.length;
  }
  return units;
}

/** Where source position `at` shows: a caret in text, else a box around the element. */
function locate(at) {
  let best = null, bestDistance = Infinity;
  for (const range of ranges(main)) {
    const distance = Math.max(range[0] - at, at - range[1], 0);
    // of adjoining texts, the later one shows a cursor on its first character
    if (distance < bestDistance || (distance === 0 && range[0] === at)) [best, bestDistance] = [range, distance];
  }
  if (!best) return null;
  const [start, end, el] = best;
  if (el.dataset.l) {
    const lines = el.dataset.l.split(",").map((l) => starts.get(blockOf(el)) + +l);
    const n = Math.max(0, lines.findLastIndex((line) => line <= at));
    const text = el.textContent.split("\n");
    const before = text.slice(0, n).reduce((sum, line) => sum + line.length + 1, 0);
    return { el, caret: textPosition(el, before + unitsOf(text[n] ?? "", Math.max(0, at - lines[n]))) };
  }
  if (!el.matches("span")) return { el };
  const text = el.textContent;
  // texts that differ from their source, e.g. `&amp;`, have only two known places: the ends
  const units = n_bytes(text) === end - start ? unitsOf(text, Math.max(0, at - start)) : at >= end ? text.length : 0;
  return { el, caret: textPosition(el, units) };
}

/** Marks source position `at`; `follow` scrolls it into view if needed. */
function mark(at, follow) {
  document.getElementById("marker")?.remove();
  const place = locate(at);
  if (!place) return;
  let rect = place.el.getBoundingClientRect();
  if (place.caret) {
    const range = document.createRange();
    range.setStart(...place.caret);
    let box = range.getClientRects()[0] ?? range.getBoundingClientRect();
    const [node, n] = place.caret;
    // an empty place can have no box, e.g. on an empty line of code: use its line break's
    if (!box.height && n < node.length) {
      range.setEnd(node, n + 1);
      box = range.getClientRects()[0] ?? box;
    }
    rect = box.height ? box : { left: rect.left, top: rect.top, bottom: rect.top + 20, height: 20, width: 2 };
  }
  const marker = document.createElement("div");
  marker.id = "marker";
  marker.className = place.caret ? "caret" : "box";
  marker.style.left = `${rect.left + scrollX}px`;
  marker.style.top = `${rect.top + scrollY}px`;
  marker.style.height = `${rect.height}px`;
  if (!place.caret) marker.style.width = `${rect.width}px`;
  document.body.append(marker);
  if (follow && (rect.top < innerHeight * 0.1 || rect.bottom > innerHeight * 0.9)) {
    scrollTo({ top: rect.top + scrollY - innerHeight / 2 });
  }
}

/** Position in `tex` of the `n`th (from 0) `letter` that prints, skipping command names. */
function letterInTex(tex, letter, n) {
  for (const { 0: token, index } of tex.matchAll(/\\[a-zA-Z]+|\\?./gsu)) {
    if (token === letter && n-- === 0) return index;
  }
  return 0;
}

/** Source position of a click, or null where nothing nearby is from the source. */
function sourceOf(event) {
  const block = event.target.closest?.("main > .block");
  const caret = document.caretPositionFromPoint?.(event.clientX, event.clientY)
    ?? document.caretRangeFromPoint?.(event.clientX, event.clientY);
  const node = caret?.offsetNode ?? caret?.startContainer;
  const offset = caret?.offset ?? caret?.startOffset ?? 0;
  let el = event.target.closest?.("img[data-s]")
    ?? (node && main.contains(node) ? (node.nodeType === Node.TEXT_NODE ? node.parentElement : node).closest?.("[data-s], [data-l]") : null);
  let before = null;
  if (el) {
    const range = document.createRange();
    range.setStart(el, 0);
    range.setEnd(node.nodeType === Node.TEXT_NODE || el.contains(node) ? node : el, el.contains(node) ? offset : 0);
    before = range.toString();
  } else {
    let nearest = Infinity;
    for (const [, , candidate] of ranges(block ?? main)) {
      const r = candidate.getBoundingClientRect();
      const dx = Math.max(r.left - event.clientX, event.clientX - r.right, 0);
      const dy = Math.max(r.top - event.clientY, event.clientY - r.bottom, 0);
      // same line first
      if (dy * 1000 + dx < nearest) [nearest, el] = [dy * 1000 + dx, candidate];
    }
    if (!el) return null;
    before = event.clientX > el.getBoundingClientRect().right ? el.textContent : "";
  }
  const base = starts.get(blockOf(el));
  if (el.dataset.l) {
    const lines = before.split("\n"), known = el.dataset.l.split(",");
    const n = Math.min(lines.length, known.length) - 1;
    return base + +known[n] + n_bytes(lines[n]);
  }
  const start = base + +el.dataset.s, end = base + +el.dataset.e;
  if (el.matches("data")) {
    const letter = [...(node?.textContent ?? "").slice(offset)][0] ?? [...(node?.textContent ?? "")].at(-1);
    const n_delimiter = (end - start - n_bytes(el.value)) / 2;
    const n = [...before].filter((c) => c === letter).length;
    return start + n_delimiter + n_bytes(el.value.slice(0, letter ? letterInTex(el.value, letter, n) : 0));
  }
  if (!el.matches("span")) return start;
  return n_bytes(el.textContent) === end - start ? start + n_bytes(before) : start;
}

document.addEventListener("click", (event) => {
  if (event.button !== 0 || !getSelection().isCollapsed || !main.contains(event.target)) return;
  // a plain click on a link follows it; Alt+click goes to its source
  if (event.target.closest("a[href], summary, input, video") && !event.altKey) return;
  const at = sourceOf(event);
  if (at === null) return;
  event.preventDefault();
  fetch("/_/click", { method: "POST", body: JSON.stringify({ doc, at }) });
});

// 🧑 "a popup preview of linked-to place like Sioyek does may also be nice"
let popupTimer = 0;
function closePopup() {
  clearTimeout(popupTimer);
  document.getElementById("popup")?.remove();
}

/** What `link` points at: the footnote, or the document from that heading on. */
async function linkTarget(link) {
  let root = main;
  if (link.pathname !== location.pathname) {
    if (!/\.(md|markdown|mdx|qmd)$/.test(link.pathname)) return null;
    const reply = await fetch(link.pathname.replace(/^\/view\//, "/_/render/"));
    if (!reply.ok) return null;
    // parsed apart from the page: nothing in it loads or runs yet
    root = new DOMParser().parseFromString(await reply.text(), "text/html").body;
    for (const img of root.querySelectorAll("img[src]")) img.src = new URL(img.getAttribute("src"), link.href);
  }
  const target = link.hash && root.querySelector(`#${CSS.escape(decodeURIComponent(link.hash.slice(1)))}`);
  if (link.hash && !target) return null;
  const shown = document.createElement("div");
  if (target && !/^H\d$/.test(target.tagName)) shown.append(target.cloneNode(true));
  else {
    const range = document.createRange();
    range.selectNodeContents(root);
    if (target) range.setStartBefore(target);
    shown.append(range.cloneContents());
  }
  for (const el of shown.querySelectorAll("[id]")) el.removeAttribute("id");
  return shown;
}

document.addEventListener("mouseover", (event) => {
  const link = event.target.closest?.("a[href]");
  if (event.target.closest?.("#popup")) return clearTimeout(popupTimer);
  if (!link || link.matches(".header") || link.origin !== location.origin) {
    clearTimeout(popupTimer);
    popupTimer = setTimeout(closePopup, POPUP_DELAY_MS);
    return;
  }
  clearTimeout(popupTimer);
  popupTimer = setTimeout(async () => {
    const shown = await linkTarget(link);
    closePopup();
    if (!shown || !link.isConnected || !link.matches(":hover")) return;
    shown.id = "popup";
    document.body.append(shown);
    const rect = link.getBoundingClientRect();
    const fitsBelow = rect.bottom + shown.offsetHeight < innerHeight;
    shown.style.top = `${fitsBelow ? rect.bottom : Math.max(0, rect.top - shown.offsetHeight)}px`;
    shown.style.left = `${Math.max(0, Math.min(rect.left, innerWidth - shown.offsetWidth))}px`;
  }, POPUP_DELAY_MS);
});

// 🧑 "We need a way to skip backwards"
document.addEventListener("keydown", (event) => {
  if (event.ctrlKey || event.metaKey || event.altKey) return;
  if (event.key === "[" || event.key === "Backspace") history.back();
  else if (event.key === "]") history.forward();
  else if (event.key === "Escape") closePopup();
});

addEventListener("resize", () => cursor !== null && mark(cursor, false));

const events = new EventSource(`/_/events/${doc}`);
events.onopen = () => { status.textContent = ""; };
events.onerror = () => { status.textContent = "disconnected"; };
events.onmessage = ({ data }) => {
  const event = JSON.parse(data);
  if (event.type === "update") {
    status.textContent = "";
    update(event);
  } else if (event.type === "missing") status.textContent = "no such file";
  else if (event.type === "go") location.assign(event.url);
  else {
    cursor = event.at;
    // a link to a heading was opened: stay there until the cursor moves
    mark(cursor, !(isFirstReveal && location.hash));
    isFirstReveal = false;
  }
};
