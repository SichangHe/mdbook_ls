/** Finds the same spot in a slide's source and its rendered text by the letters around it, like
 * ltxp's `text.rs`: Slidev rewrites Markdown too much to track positions through it. */
const CONTEXT = 40;
/** Fewest agreeing letters to trust a match, unless the text has fewer. */
const MIN_MATCH = 8;
/** Farthest from the expected place, in letters, that a match on one side alone may be. */
const MAX_DISTANCE = 250;
/** Source that is not shown: comments and notes, tags, link targets, code fence options. */
const HIDDEN = /<!--[\s\S]*?-->|<\/?[a-zA-Z][^<>]*>|(?<=\])\([^()\n]*\)|^[ \t]*(?:```|~~~).*$|^:::?.*$|^::\w+::$/gm;

/** Letters and digits of `text`, with each one's UTF-16 index. */
export function letters(text, isSource) {
  const shown = isSource ? text.replace(HIDDEN, (hidden) => hidden.replace(/[^\n]/g, " ")) : text;
  const chars = [], at = [];
  let i = 0;
  for (const c of shown) {
    for (const d of c.normalize("NFKD").toLowerCase()) {
      if (/[\p{L}\p{N}]/u.test(d)) {
        chars.push(d);
        at.push(i);
      }
    }
    i += c.length;
  }
  return { chars, at, text };
}

/** Place in `hay` that best fits `before`|`after`; among equals, the one nearest `prefer`. */
function bestSplit(hay, before, after, prefer) {
  let best = 0, bestScore = -1;
  for (let p = 0; p <= hay.length; p++) {
    let a = 0, b = 0;
    while (a < before.length && a < p && hay[p - a - 1] === before[before.length - a - 1]) a++;
    while (b < after.length && p + b < hay.length && hay[p + b] === after[b]) b++;
    if (a + b > bestScore || (a + b === bestScore && Math.abs(p - prefer) < Math.abs(best - prefer))) [best, bestScore] = [p, a + b];
  }
  return [best, bestScore];
}

/** Index in `to.text` of the spot at `index` of `from.text`, or null if nothing fits. */
export function transfer(from, to, index) {
  if (!to.chars.length || !from.chars.length) return null;
  // the spot belongs to the letter after it, unless it directly follows a word
  let n = from.at.findIndex((i) => i >= index);
  if (n < 0) n = from.chars.length;
  const afterWord = n > 0 && from.at[n] !== index && from.at[n - 1] === index - 1;
  const before = from.chars.slice(Math.max(0, n - CONTEXT), n), after = from.chars.slice(n, n + CONTEXT);
  const prefer = Math.round((n / from.chars.length) * to.chars.length);
  const need = Math.min(MIN_MATCH, from.chars.length, to.chars.length);
  let [place, score] = bestSplit(to.chars, before, after, prefer);
  // nothing matches right there, e.g. in a formula: use the nearest text around it that does
  for (let skip = 1; score < need && skip < CONTEXT - need; skip++) {
    const sides = [bestSplit(to.chars, before.slice(0, -skip), [], prefer), bestSplit(to.chars, [], after.slice(skip), prefer)]
      .filter(([p]) => Math.abs(p - prefer) <= MAX_DISTANCE)
      .sort((x, y) => y[1] - x[1]);
    if (sides.length) [place, score] = sides[0];
  }
  if (score < need) return null;
  if (afterWord || place === to.chars.length) return to.at[place - 1] + 1;
  return to.at[place];
}
