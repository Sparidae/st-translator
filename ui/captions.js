import { mergeLine } from './live-line.js';

const box = document.querySelector('section');
const [source, target] = box.children;
let clear, latest;
window.__TAURI__.event.listen('caption', ({payload}) => {
  if (payload && latest && payload.line.id < latest.id) return;
  clearTimeout(clear);
  if (!payload) {
    latest = null;
    box.hidden = true;
    source.textContent = target.textContent = '';
    return;
  }
  const { line, fontSize, bilingual } = payload;
  if (line.id !== latest?.id) box.style.fontSize = fontSize + 'px';
  latest = mergeLine(latest, line);
  const original = bilingual && latest.original !== latest.translation ? latest.original : '';
  box.hidden = !latest.translation && (!latest.preview || !original);
  if (box.hidden) return;
  if (source.textContent !== original) source.textContent = original;
  if (target.textContent !== latest.translation) target.textContent = latest.translation;
  while (box.offsetHeight > innerHeight && parseInt(box.style.fontSize) > 14) {
    box.style.fontSize = (parseInt(box.style.fontSize) - 1) + 'px';
  }
  clear = setTimeout(() => { box.hidden = true; }, 6500);
});
