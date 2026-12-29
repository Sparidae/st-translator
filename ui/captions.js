import { mergeLine } from './live-line.js';

const box = document.querySelector('section');
const [source, target] = box.children;
let latest, visibleId, expiry, handoff;

function paint(fontSize, bilingual) {
  clearTimeout(handoff);
  handoff = null;
  clearTimeout(expiry);
  const { id, original, translation, preview } = latest;
  const top = bilingual && original !== translation ? original : '';
  if (!translation && (!preview || !top)) {
    box.hidden = true;
    return;
  }

  expiry = setTimeout(() => { box.hidden = true; }, 6500);
  const fresh = id !== visibleId;
  if (!fresh && !box.hidden && source.textContent === top && target.textContent === translation) return;
  if (fresh) box.style.fontSize = fontSize + 'px';
  visibleId = id;
  box.hidden = false;
  if (source.textContent !== top) source.textContent = top;
  if (target.textContent !== translation) target.textContent = translation;

  // Shrink only when the current sentence outgrows the window.
  const height = box.offsetHeight;
  if (height > innerHeight) {
    const size = parseInt(box.style.fontSize);
    box.style.fontSize = Math.max(14, Math.floor(size * (innerHeight - 18) / (height - 18))) + 'px';
  }
}

window.__TAURI__.event.listen('caption', ({payload}) => {
  if (!payload) {
    clearTimeout(expiry);
    clearTimeout(handoff);
    latest = visibleId = handoff = null;
    box.hidden = true;
    source.textContent = target.textContent = '';
    return;
  }
  const { line, fontSize, bilingual } = payload;
  if (latest && line.id < latest.id) return;
  latest = mergeLine(latest, line);

  // Hold the previous pair briefly, never pair the new source with the old translation.
  if (line.id !== visibleId && !box.hidden && target.textContent && line.preview && !latest.translation) {
    if (bilingual) handoff ??= setTimeout(() => paint(fontSize, bilingual), 240);
    return;
  }
  paint(fontSize, bilingual);
});
