export function mergeLine(previous, line) {
  if (!line.preview || previous?.id !== line.id) return line;
  if (!previous.preview) return previous;
  if (!line.translation) return { ...line, translation: previous.translation };

  // 翻译可能落后于听写。新译文足够读出一小段时再替换上一版。
  const threshold = /\p{Script=Latin}/u.test(line.translation) ? 8 : 4;
  if (line.translation.trim().length < Math.min(threshold, previous.translation.length)) return previous;
  return { ...previous, translation: line.translation };
}
