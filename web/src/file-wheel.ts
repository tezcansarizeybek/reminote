// SVG geometry adapted from wheel-geometry.mjs (ce6011a). See public/THIRD-PARTY-NOTICES.txt.
export const SIZE = 320,
  RADIUS = SIZE * 0.44,
  INNER = RADIUS * 0.407;
const rad = (degrees: number) => (degrees * Math.PI) / 180;
export const point = (radius: number, degrees: number) => ({
  x: 160 + radius * Math.cos(rad(degrees)),
  y: 160 - radius * Math.sin(rad(degrees)),
});
export const angle = (count: number, index: number) => (count === 3 ? 180 : 90) - (index * 360) / count;
const xy = (p: { x: number; y: number }) => `${p.x.toFixed(4)},${p.y.toFixed(4)}`;
export function petal(count: number, index: number) {
  const delta = 360 / count,
    mid = angle(count, index),
    a = mid - delta / 2 + 0.9,
    b = mid + delta / 2 - 0.9;
  const corner = Math.min(10, (INNER * rad(delta)) / 4),
    oi = ((corner / RADIUS) * 180) / Math.PI,
    ii = ((corner / INNER) * 180) / Math.PI;
  const largeOuter = b - a - 2 * oi > 180 ? 1 : 0,
    largeInner = b - a - 2 * ii > 180 ? 1 : 0;
  return `M${xy(point(RADIUS - corner, a))} C${xy(point(RADIUS, a))} ${xy(point(RADIUS, a))} ${xy(point(RADIUS, a + oi))} A${RADIUS},${RADIUS} 0 ${largeOuter} 0 ${xy(point(RADIUS, b - oi))} C${xy(point(RADIUS, b))} ${xy(point(RADIUS, b))} ${xy(point(RADIUS - corner, b))} L${xy(point(INNER + corner, b))} C${xy(point(INNER, b))} ${xy(point(INNER, b))} ${xy(point(INNER, b - ii))} A${INNER},${INNER} 0 ${largeInner} 1 ${xy(point(INNER, a + ii))} C${xy(point(INNER, a))} ${xy(point(INNER, a))} ${xy(point(INNER + corner, a))} Z`;
}

export const modes = ['convert', 'resize', 'pdf', 'compress', 'ocr', 'note'] as const;
export type Mode = (typeof modes)[number];
type Keys = Pick<DragEvent, 'shiftKey' | 'altKey' | 'metaKey' | 'ctrlKey'>;

export function shortcut(keys: Keys, mac: boolean): Mode | undefined {
  const command = keys.metaKey || (!mac && keys.ctrlKey);
  const mask = Number(keys.shiftKey) + 2 * Number(keys.altKey) + 4 * Number(command);
  return ([undefined, 'convert', 'resize', 'compress', 'pdf', 'ocr', 'note', undefined] as const)[mask];
}

export const isPdf = (file: File) => file.type === 'application/pdf' || /\.pdf$/i.test(file.name);
export const isText = (file: File) => /\.(txt|md|csv|log|json)$/i.test(file.name);
export const isImage = (file: File) =>
  /^image\/(jpeg|png|webp|bmp|gif)$/i.test(file.type) || /\.(jpe?g|png|webp|bmp|gif)$/i.test(file.name);

export function suggestions(files: File[]): Mode[] {
  if (!files.length) return [];
  if (files.every(isImage)) return [...modes];
  if (files.every((f) => isPdf(f) || isImage(f))) return ['pdf', 'ocr', 'note'];
  if (files.every((f) => isPdf(f) || isImage(f) || isText(f))) return ['note', 'ocr'];
  return ['note'];
}
// Screen coordinates in the SVG viewBox. The hub keeps the keyboard choice.
export function hit(x: number, y: number, fallback: Mode): Mode {
  const distance = Math.hypot(x - 160, y - 160);
  if (distance < INNER || distance > RADIUS) return fallback;
  const clockwise = (Math.atan2(x - 160, 160 - y) * 180) / Math.PI;
  return modes[(Math.round(clockwise / 60) + 6) % 6];
}
