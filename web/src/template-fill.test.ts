import assert from 'node:assert/strict';
import test from 'node:test';
import { fillPlaceholders, isoWeek } from './template-fill.ts';

const now = new Date(2026, 11, 22, 9, 5);

test('ISO week numbers', () => {
  assert.equal(isoWeek(now), 52);
  assert.equal(isoWeek(new Date(2027, 0, 1)), 53);
  assert.equal(isoWeek(new Date(2027, 0, 4)), 1);
  assert.equal(isoWeek(new Date(2026, 0, 1)), 1);
});

test('placeholders are filled in the given language', () => {
  assert.equal(fillPlaceholders('{{tarih}} · {{gun}} · {{saat}} · {{hafta}}. hafta', now, 'tr'), '22 Aralık 2026 · Salı · 09:05 · 52. hafta');
  assert.equal(fillPlaceholders('{{ Date }} ({{day}})', now, 'en'), 'December 22, 2026 (Tuesday)');
  assert.equal(fillPlaceholders('{{gün}} {{GUN}}', now, 'de'), 'Dienstag Dienstag');
});

test('unknown placeholders and plain braces are kept', () => {
  assert.equal(fillPlaceholders('{{isim}} {tarih} {{p0}}', now, 'tr'), '{{isim}} {tarih} {{p0}}');
});
