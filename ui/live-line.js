const graphemes = new Intl.Segmenter('und', { granularity: 'grapheme' });

function units(text) {
  const result = [];
  for (const { segment, index } of graphemes.segment(text)) {
    const key = segment.normalize('NFKC').toLowerCase();
    if (/^[\s\p{P}]+$/u.test(key)) continue;
    result.push({ key, start: index, end: index + segment.length });
  }
  return result;
}

function editableFrom(chars, translated) {
  const latin = c => /[\p{Script=Latin}\p{N}]/u.test(c.key);
  let i = chars.length;
  if (!latin(chars[i - 1])) return Math.max(0, i - (translated ? 5 : 3));
  for (let words = translated ? 2 : 1; words && i && latin(chars[i - 1]); words--) {
    i--;
    while (i && latin(chars[i - 1]) && chars[i - 1].end === chars[i].start) i--;
  }
  return i;
}

function stableText(shown, incoming, translated) {
  if (!shown || incoming === shown) return incoming;
  const old = units(shown);
  const next = units(incoming);
  // A decoder restart must catch up before it can revise visible text.
  if (next.length < old.length) return shown;
  let common = 0;
  while (common < old.length && old[common].key === next[common].key) common++;
  if (common === next.length) return shown;
  if (old.length && common < editableFrom(old, translated)) return shown;
  // Keep the spelling and punctuation of the visible prefix, not its trailing stop.
  if (!common) return incoming;
  return shown.slice(0, old[common - 1].end) + incoming.slice(next[common - 1].end);
}

export function mergeLine(previous, line) {
  if (!line.preview || previous?.id !== line.id) return line;
  if (!previous.preview) return previous;
  if (!line.translation) {
    const original = stableText(previous.original, line.original, false);
    return { ...line, original, translation: previous.translation };
  }
  const translation = stableText(previous.translation, line.translation, true);
  return { ...previous, translation };
}
