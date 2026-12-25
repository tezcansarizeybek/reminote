import assert from 'node:assert/strict';
import test from 'node:test';
import { checklistItems, toggleTask } from './checklist.ts';
import { renderMarkdown } from './markdown.ts';

const source = '> - [ ] quoted\n\n```\n- [ ] code\n```\n- [ ] one\n- [ ] \n- [x] two';

test('checklist items are numbered like the rendered checkboxes', () => {
  assert.deepEqual(checklistItems(source).map((i) => i.text), ['quoted', 'one', 'two']);
  assert.equal(renderMarkdown(source).match(/type="checkbox"/g)?.length, 3);
  assert.equal(toggleTask(source, 1, true), source.replace('[ ] one', '[x] one'));
});

test('shared text cannot bring scripts or tags', () => {
  const html = renderMarkdown('[a](javascript:alert(1)) [b](java&#115;cript:alert(1)) ![c](data:x) <img src=x onerror=alert(1)>\n\n[d]: javascript:alert(1)\n[d]');
  assert.doesNotMatch(html, /<a|<img/);
  assert.match(renderMarkdown('[ok](https://example.com)'), /<a href="https:\/\/example.com">ok<\/a>/);
  assert.match(renderMarkdown('`<b>`'), /<code>&lt;b&gt;<\/code>/);
});
