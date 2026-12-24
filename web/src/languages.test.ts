import assert from 'node:assert/strict';
import test from 'node:test';
import { formatJson, jsonErrorOffset, mixedIndentation, parseCsv, sniffLanguage, trailingWhitespace } from './languages.ts';

test('content tells the language of a file without a useful name', () => {
  assert.equal(sniffLanguage('#!/usr/bin/env python3\nprint(1)'), 'Python');
  assert.equal(sniffLanguage('#!/bin/bash\necho hi'), 'Shell');
  assert.equal(sniffLanguage('<?php echo 1;'), 'PHP');
  assert.equal(sniffLanguage('<!DOCTYPE html>\n<html></html>'), 'HTML');
  assert.equal(sniffLanguage('{"a": [1, 2]}'), 'JSON');
  assert.equal(sniffLanguage('[1, 2'), 'JSON');
  assert.equal(sniffLanguage('---\ntitle: x\n---\n\n# Hello'), 'Markdown');
  assert.equal(sniffLanguage('---\nname: x\nitems:\n  - a\n'), 'YAML');
  assert.equal(sniffLanguage('# Shopping\n\n- milk'), 'Markdown');
  assert.equal(sniffLanguage('SELECT id, name\nFROM users WHERE id = 1;'), 'SQL');
  assert.equal(sniffLanguage('import os\n\ndef main():\n    pass\n'), 'Python');
  assert.equal(sniffLanguage("import { a } from './a';\nexport const b = a;"), 'JavaScript');
  assert.equal(sniffLanguage('export interface A { b: string }'), 'TypeScript');
  assert.equal(sniffLanguage('body {\n  color: red;\n}'), 'CSS');
  assert.equal(sniffLanguage('Just a few words to remember.'), null);
  assert.equal(sniffLanguage(''), null);
});

test('JSON errors point at the right place', () => {
  const text = '{\n  "a": 1,\n}';
  assert.equal(jsonErrorOffset(text, 'Unexpected token } in JSON at position 12'), 12);
  assert.equal(jsonErrorOffset(text, 'Expected double-quoted property name in JSON at position 12 (line 3 column 1)'), 12);
  assert.equal(jsonErrorOffset(text, 'JSON.parse: expected double-quoted property name at line 3 column 1 of the JSON data'), 12);
  assert.equal(jsonErrorOffset('{', 'Unexpected end of JSON input'), 1);
  assert.equal(formatJson('{"a":[1,{"b":2}]}'), '{\n  "a": [\n    1,\n    {\n      "b": 2\n    }\n  ]\n}\n');
  assert.equal(formatJson('{a:1}'), null);
});

test('CSV keeps quoted separators, quotes and new lines', () => {
  assert.deepEqual(parseCsv('a,b\n"x, y","say ""hi"""\n"multi\nline",2'), [['a', 'b'], ['x, y', 'say "hi"'], ['multi\nline', '2']]);
  assert.deepEqual(parseCsv('a;b\r\n1;2\r\n'), [['a', 'b'], ['1', '2']]);
  assert.deepEqual(parseCsv('a\tb\n1\t2'), [['a', 'b'], ['1', '2']]);
});

test('whitespace hints', () => {
  assert.deepEqual(trailingWhitespace('a  \n  \nb\t\nc'), [[0, 1], [2, 1]]);
  assert.deepEqual(mixedIndentation('a\n  b\n  c\n\td\n'), [3]);
  assert.deepEqual(mixedIndentation('a\n\tb\n\t  c\n'), [], 'alignment after tabs is fine');
  assert.deepEqual(mixedIndentation('a\n \t b\n'), [1]);
});
