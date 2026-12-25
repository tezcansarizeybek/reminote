import assert from 'node:assert/strict';
import test from 'node:test';
import { productCode } from './barcode.ts';

test('real codes pass, misread ones do not', () => {
  assert.equal(productCode('8690504034056'), productCode('869 0504 034056'));
  assert.equal(productCode('4006381333931'), '4006381333931');
  assert.equal(productCode('4006381333932'), null);
  assert.equal(productCode('96385074'), '0000096385074');
  assert.equal(productCode('https://example.com'), null);
  assert.equal(productCode('12345'), null);
});
test('the same product has one code however it is written', () => {
  assert.equal(productCode('036000291452'), '0036000291452');
  assert.equal(productCode('0036000291452'), '0036000291452');
});
