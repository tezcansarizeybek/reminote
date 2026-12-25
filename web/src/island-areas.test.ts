import assert from 'node:assert/strict';
import test from 'node:test';
import { pulled, rectangle } from './island-areas.ts';

const near = (a: object, b: object) => { for (const [k, v] of Object.entries(b)) assert.ok(Math.abs((a as Record<string, number>)[k] - v) < 1e-9, `${k}: ${JSON.stringify(a)}`); };

test('a rectangle grows from its corner in every direction', () => {
  near(rectangle({ x: 0.5, y: 0.5 }, { x: 0.7, y: 0.6 }), { x: 0.5, y: 0.5, width: 0.2, height: 0.1 });
  near(rectangle({ x: 0.5, y: 0.5 }, { x: 0.2, y: 0.1 }), { x: 0.2, y: 0.1, width: 0.3, height: 0.4 });
});
test('a fixed shape stays inside the picture', () => {
  const r = rectangle({ x: 0.9, y: 0.5 }, { x: 1, y: 1 }, 1);
  near(r, { x: 0.9, y: 0.5, width: 0.1, height: 0.1 });
  const up = rectangle({ x: 0.9, y: 0.2 }, { x: 0, y: 0 }, 2);
  near(up, { x: 0.5, y: 0, width: 0.4, height: 0.2 });
});
test('handles move their own sides', () => {
  const a = { x: 0.2, y: 0.2, width: 0.4, height: 0.4 };
  near(pulled(a, 'e', { x: 0.9, y: 0.99 }), { x: 0.2, y: 0.2, width: 0.7, height: 0.4 });
  near(pulled(a, 'n', { x: 0, y: 0.1 }), { x: 0.2, y: 0.1, width: 0.4, height: 0.5 });
  near(pulled(a, 'nw', { x: 0.1, y: 0.1 }), { x: 0.1, y: 0.1, width: 0.5, height: 0.5 });
  // Over the opposite side it turns around instead of getting lost.
  near(pulled(a, 'w', { x: 0.8, y: 0 }), { x: 0.6, width: 0.2 });
  assert.equal(pulled({ ...a, start: 3 }, 'se', { x: 0.5, y: 0.5 }).start, 3);
});
