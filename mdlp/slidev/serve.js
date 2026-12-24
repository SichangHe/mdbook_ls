/** Runs the deck's own Slidev with one more Vite plugin, which shows unsaved text and syncs
 * positions. `mdlp` starts it as `node --input-type=module`, with this file's text and talks to it
 * in JSON lines: in `start`, `text`, `cursor`; out `url`, `click`, `error`. */
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { createInterface } from "node:readline";
import { pathToFileURL } from "node:url";

/** Settings read only at startup, as in Slidev's `cli.ts`. */
const RESTART_FIELDS = ["addons", "drawings", "record", "monaco", "pwa", "math", "typst", "twoslash", "routerMode", "fonts", "css", "comark", "mdc", "editor", "theme", "seoMeta"];
const output = process.stdout.write.bind(process.stdout);
const say = (msg) => output(`${JSON.stringify(msg)}\n`);
// anything Slidev prints must not mix with messages
process.stdout.write = process.stderr.write.bind(process.stderr);
/** Unsaved text of files open in the editor. */
const texts = new Map();
let deck = null, server = null, options = null, cursor = null, clicked = null, isRestarting = false, isUpdating = false, isCursorWaiting = false;
/** Ends the wait for the page to load an update. */
let onLoaded = () => {};
/** Longest such wait, in case the page is gone or Slidev failed; its first compile is slow. */
const MAX_LOAD_MS = 3000;
/** Files to show again. */
const changed = new Set();

/** Shows changed files, each once the page has loaded the one before. Vite dates a change by its
 * start, so a slide the page loads before Slidev has applied the change passes as newer, and stays. */
async function update() {
  if (isUpdating) return;
  isUpdating = true;
  while (server && changed.size) {
    const [file] = changed;
    changed.delete(file);
    if (!Object.keys(options.data.markdownFiles).some((f) => path.resolve(f) === file)) continue;
    const loaded = new Promise((resolve) => {
      onLoaded = resolve;
      setTimeout(resolve, MAX_LOAD_MS);
    });
    server.watcher.emit("change", file);
    await loaded;
  }
  isUpdating = false;
  if (isCursorWaiting) sendCursor();
}

/** The slide of file `file` that has line `line`, with its source text from its first line. */
function slideAt(file, line) {
  const { slides, markdownFiles } = options.data;
  const k = slides.findIndex(({ source }) => path.resolve(source.filepath) === file && source.start <= line && line < Math.max(source.end, source.start + 1));
  if (k < 0) return null;
  const { source } = slides[k];
  const lines = (texts.get(file) ?? markdownFiles[source.filepath].raw).split("\n");
  // the part shown on the slide starts after the frontmatter
  const start = Math.min(source.contentStart, source.end);
  return { no: k + 1, file, start, lines: lines.slice(start, source.end) };
}

function sendCursor() {
  // it may be in a slide that is not there yet
  isCursorWaiting = isUpdating;
  if (isUpdating) return;
  const { file, line, column } = cursor ?? {};
  const slide = server && file && slideAt(file, line);
  if (!slide) return;
  const n = line - slide.start;
  const index = n < 0 ? 0 : slide.lines.slice(0, n).reduce((sum, l) => sum + l.length + 1, 0) + column;
  server.ws.send("mdlp:reveal", { no: slide.no, source: slide.lines.join("\n"), index, isClick: clicked?.file === file && clicked.line === line && clicked.column === column });
}

/** Source position of the letter at `index` of a slide's shown text; the slide's start if null. */
function sourceOf({ no, text, index }) {
  const source = options.data.slides[no - 1]?.source;
  const slide = source && slideAt(path.resolve(source.filepath), source.start);
  if (!slide) return null;
  const content = slide.lines.join("\n");
  const at = index === null ? null : deck.transfer(deck.letters(text, false), deck.letters(content, true), index);
  const before = content.slice(0, at ?? 0).split("\n");
  return { file: slide.file, line: slide.start + before.length - 1, column: before.at(-1).length };
}

/** Comments and code, whose tags draw nothing. */
const NOT_DRAWN = /<!--[\s\S]*?-->|^[ \t]*(```|~~~)[\s\S]*?^[ \t]*\1|`[^`\n]+`/gm;

/** Line of a tag on the slide at `at`, null if not found: the `nthOfFile`th tag `name` that names
 * `file`, else, e.g. for `:src="image"`, the `nth` tag `name`. Slots can show in another order than
 * the source's, so the file comes first. `![]()` counts as `img`. */
function tagLine({ file: source, line }, { name, nth, file, nthOfFile }) {
  const { start, lines } = slideAt(source, line);
  const kebab = name.replace(/\B[A-Z]/g, "-$&").toLowerCase();
  const drawn = lines.join("\n").replace(NOT_DRAWN, (text) => text.replace(/[^\n]/g, " "));
  const image = name === "img" ? "|(?<!\\\\)!\\[[^\\]]*\\](?:\\([^)\\n]*)?" : "";
  const tags = [...drawn.matchAll(new RegExp(`<(?:${name}|${kebab})(?![\\w-])[^>]*${image}`, "g"))];
  const ofFile = file ? tags.filter(([tag]) => tag.includes(file) || tag.includes(encodeURI(file))) : [];
  const tag = ofFile.length ? ofFile[nthOfFile] : tags[nth];
  return tag ? start + drawn.slice(0, tag.index).split("\n").length - 1 : null;
}

/** What an agent needs to know of one dragged element. */
function moveText({ what, tag, from, to, slide: [width, height], ...spot }) {
  const at = sourceOf(spot);
  if (!at) return null;
  const line = tag ? tagLine(at, tag) : spot.index === null ? null : at.line;
  const file = path.relative(path.dirname(deck.entry), at.file);
  const place = line === null ? `on the slide starting at line ${at.line + 1}, exact line unknown` : `line ${line + 1}`;
  return `In ${file} ${place} (slide ${spot.no}), move ${what} from x=${from.x} y=${from.y} to x=${to.x} y=${to.y}. It is ${to.width}×${to.height}; x and y are its top left corner on the ${width}×${height} px slide.`;
}

function plugin(match, client) {
  const files = { "/@mdlp/match.js": match, "/@mdlp/client.js": client };
  return {
    name: "mdlp",
    enforce: "pre",
    // images keep their file names, which tell the page's images apart
    config: () => ({ build: { assetsInlineLimit: 0 } }),
    resolveId: (id) => (id in files ? id : null),
    load: (id) => files[id] ?? null,
    // not `transformIndexHtml`, which Slidev 52 does not run
    transform: (code, id) => (/\/client\/main\.ts(\?|$)/.test(id) ? `${code}\nimport("/@mdlp/client.js");` : null),
    // runs before Slidev's own handler, which reads the text through `ctx.read`
    handleHotUpdate(ctx) {
      const text = texts.get(path.resolve(ctx.file));
      if (text !== undefined) ctx.read = () => text;
    },
    configureServer({ ws, middlewares }) {
      // Slidev lets any website post new slides
      middlewares.use((req, res, next) => {
        const { origin, host } = req.headers;
        if (!origin || origin === `http://${host}`) return next();
        res.statusCode = 403;
        res.end();
      });
      ws.on("mdlp:ready", sendCursor);
      ws.on("mdlp:loaded", () => onLoaded());
      ws.on("mdlp:click", (spot) => {
        clicked = sourceOf(spot);
        if (clicked) say({ type: "click", ...clicked });
      });
      ws.on("mdlp:move", (moves, page) => page.send("mdlp:moved", moves.map(moveText).filter(Boolean).join("\n")));
    },
  };
}

/** Ends the wait when a change updates nothing on a page; runs after Slidev's own handler. */
const afterSlidev = {
  name: "mdlp:after",
  enforce: "post",
  handleHotUpdate({ modules, server }) {
    if (!modules.length || !server.ws.clients.size) onLoaded();
  },
};

async function loadData(changedOnDisk) {
  const { slidev, entry } = deck;
  const unsaved = {};
  for (const file of Object.keys(options.data.markdownFiles)) {
    const text = texts.get(path.resolve(file));
    if (text !== undefined) unsaved[file] = text;
  }
  const loaded = await slidev.parser.load(options, entry, { ...changedOnDisk, ...unsaved }, "dev");
  const { themeMeta } = options.data;
  const data = { ...loaded, themeMeta, config: slidev.parser.resolveConfig(loaded.headmatter, themeMeta, entry) };
  const same = (field) => JSON.stringify(data.config[field]) === JSON.stringify(options.data.config[field]);
  if (RESTART_FIELDS.every(same)) return data;
  // restart once these are saved: Slidev reads them from disk
  const saved = await slidev.parser.load(options, entry, {}, "dev");
  const savedConfig = slidev.parser.resolveConfig(saved.headmatter, themeMeta, entry);
  if (RESTART_FIELDS.some((field) => JSON.stringify(savedConfig[field]) !== JSON.stringify(options.data.config[field]))) {
    restart();
    return false;
  }
  for (const field of RESTART_FIELDS) data.config[field] = options.data.config[field];
  return data;
}

async function start() {
  const { slidev, entry, match, client, port } = deck;
  options = await slidev.resolveOptions({ entry }, "dev");
  const viteOptions = { server: { host: "127.0.0.1", port }, logLevel: "warn", plugins: [plugin(match, client), afterSlidev] };
  server = await slidev.createServer(options, viteOptions, { onRestart: restart, loadData });
  await server.listen();
  // keep the address after a restart, so open pages reconnect
  deck.port = server.httpServer.address().port;
  for (const file of texts.keys()) changed.add(file);
  update();
}

async function restart() {
  if (isRestarting) return;
  isRestarting = true;
  await server?.close();
  server = null;
  await start().catch((e) => say({ type: "error", message: String(e.message ?? e) }));
  isRestarting = false;
}

for await (const line of createInterface({ input: process.stdin })) {
  const msg = JSON.parse(line);
  if (msg.type === "start") {
    try {
      const { letters, transfer } = await import(`data:text/javascript,${encodeURIComponent(msg.match)}`);
      // Slidev exports its main file to `import` only, which cannot look from the deck's folder
      const manifest = createRequire(msg.entry).resolve("@slidev/cli/package.json");
      const main = path.join(path.dirname(manifest), JSON.parse(fs.readFileSync(manifest, "utf8")).main);
      deck = { ...msg, letters, transfer, slidev: await import(pathToFileURL(main)) };
      process.chdir(path.dirname(msg.entry));
      await start();
      say({ type: "url", url: `http://127.0.0.1:${deck.port}/` });
    } catch (e) {
      say({ type: "error", message: String(e.message ?? e) });
      process.exit(1);
    }
  } else if (msg.type === "text") {
    if (msg.text === null) texts.delete(msg.file);
    else texts.set(msg.file, msg.text);
    changed.add(msg.file);
    update();
  } else {
    cursor = msg;
    sendCursor();
  }
}
await server?.close();
process.exit(0);
