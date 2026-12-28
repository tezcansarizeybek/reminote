import assert from 'node:assert/strict';
import test from 'node:test';
import { unusedAttachments, type AttachmentScan } from './attachment-scan.ts';

const [copy, history, trash, note, shared, unused] = Array.from('abcdef', (x) => x.repeat(24));
const scan: AttachmentScan = {
  uid: 'u', seq: '7', ids: [copy, history, trash, note, shared, unused],
  records: [
    ['docs', 'one', { deleted: true }],
    ['docs', 'two', { deleted: false, document: { attachment: copy } }],
    ['docs', 'one', { deleted: false, document: { attachment: history } }],
    ['trash', 't', { deleted: false, document: { record: { attachment: trash } } }],
    ['notes', 'lazy', { deleted: false, document: { content: '![img](att:' + note + ')' } }],
  ],
};

test('copies, historical bodies, trash, lazy notes and local shared references survive', async () => {
  assert.deepEqual(await unusedAttachments(scan, async (_, __, box) => box, [{ attachment: shared }]), [unused]);
});

test('unreadable or incomplete records abort the whole scan', async () => {
  await assert.rejects(unusedAttachments(scan, async () => { throw new Error('locked'); }, []));
  await assert.rejects(unusedAttachments(scan, async () => ({ deleted: false }), []));
});
