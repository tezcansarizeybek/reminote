import assert from 'node:assert/strict';
import test from 'node:test';
import {
  CellError, Unsupported, colName, colNumber, editText, evaluate, formatValue, formulaAreas, shiftFormula, storedFormula, typedValue, type Value,
} from './sheet.ts';

const cells: Record<string, Value> = { A1: 1, A2: 2, A3: 3, A4: 'elma', B1: 10, B2: 20, B3: 30, B4: 40, C1: new CellError('#DIV/0!'), D1: 'a', D2: 'B', D3: 'elma' };
const source = {
  cell: ({ sheet, row, col }: { sheet: string | null; row: number; col: number }) => (sheet === 'Diğer sayfa' ? 7 : cells[colName(col) + row] ?? null),
  size: () => ({ rows: 4, cols: 4 }),
  now: new Date(2026, 11, 29, 12),
};
const calc = (f: string) => { const v = evaluate(f, source); return v instanceof CellError ? v.code : v; };

test('columns', () => {
  for (const n of [1, 26, 27, 702, 703, 16384]) assert.equal(colNumber(colName(n)), n);
  assert.equal(colName(16384), 'XFD');
});

test('operators keep the order spreadsheets use', () => {
  assert.equal(calc('1+2*3'), 7);
  assert.equal(calc('-2^2'), 4);
  assert.equal(calc('2^3^2'), 64);
  assert.equal(calc('50%*A2'), 1);
  assert.equal(calc('"x"&1+1'), 'x2');
  assert.equal(calc('0.1+0.2-0.3'), 0);
  assert.equal(calc('A1<>A2'), true);
  assert.equal(calc('"ABC"="abc"'), true);
  assert.equal(calc('1/0'), '#DIV/0!');
  assert.equal(calc('D1+1'), '#VALUE!');
  assert.equal(calc('E9'), 0);
});

test('functions', () => {
  assert.equal(calc('SUM(A1:A4,B1)'), 16);
  assert.equal(calc('SUM(A:A)'), 6);
  assert.equal(calc('AVERAGE(A1:A3)'), 2);
  assert.equal(calc('MIN(A1:B3)&"/"&MAX(A1:B3)'), '1/30');
  assert.equal(calc('MIN(D1:D3)'), 0);
  assert.equal(calc('COUNT(A1:C1)&COUNTA(A1:A4)'), '24');
  assert.equal(calc('IF(A1>5,"çok","az")'), 'az');
  assert.equal(calc('IFERROR(C1,"yok")'), 'yok');
  assert.equal(calc('SUM(C1,1)'), '#DIV/0!');
  assert.equal(calc('SUMIF(A1:A3,">=2",B1:B3)'), 50);
  assert.equal(calc('COUNTIF(D1:D3,"E*")'), 1);
  assert.equal(calc('SUMIFS(B1:B3,A1:A3,">1",A1:A3,"<3")'), 20);
  assert.equal(calc('VLOOKUP(2,A1:B3,2,FALSE)'), 20);
  assert.equal(calc('VLOOKUP(9,A1:B3,2,FALSE)'), '#N/A');
  assert.equal(calc('INDEX(B1:B3,MATCH(3,A1:A3,0))'), 30);
  assert.equal(calc('ROUND(1.005,2)'), 1.01);
  assert.equal(calc('ROUND(-2.5,0)'), -3);
  assert.equal(calc('ROUND(1234,-2)'), 1200);
  assert.equal(calc('MOD(-3,2)'), 1);
  assert.equal(calc('SUMPRODUCT(A1:A3,B1:B3)'), 140);
  assert.equal(calc("'Diğer sayfa'!A1+1"), 8);
  assert.equal(calc('YEAR(TODAY())*100+MONTH(DATE(2024,14,1))'), 202602);
  assert.equal(calc('DATE(2026,12,29)'), 46385);
});

test('what is not known here is left to others, not guessed', () => {
  for (const f of ['WEBSERVICE("x")', 'Toplam*2', 'A1:A3*2', '{1,2}', 'Table1[Fiyat]', 'SUM(']) assert.throws(() => evaluate(f, source), Unsupported, f);
  assert.equal(formulaAreas('OFFSET(A1,1,1)'), null);
  assert.equal(formulaAreas('SUM(A1:B2)+C3')?.length, 2);
  assert.equal(formulaAreas('WEBSERVICE(A1)')?.length, 1);
});

test('shared formulas move with their cell', () => {
  assert.equal(shiftFormula('A1+$B$2*SUM(C$1:C1)', 2, 1), 'B3+$B$2*SUM(D$1:D3)');
  assert.equal(shiftFormula('"A1"&LOG10(A1)', 1, 0), '"A1"&LOG10(A2)');
  assert.equal(shiftFormula("'A1 B'!A1", 1, 0), "'A1 B'!A2");
  assert.equal(shiftFormula('A1', -1, 0), '#REF!');
  assert.equal(shiftFormula('SUM(A:B)', 3, 1), 'SUM(B:C)');
});

test('typed text', () => {
  assert.equal(typedValue('12,5', 'General', 'tr'), 12.5);
  assert.equal(typedValue('1.234,5', 'General', 'tr'), 1234.5);
  assert.equal(typedValue('12.5', 'General', 'en'), 12.5);
  assert.equal(typedValue('1,234', 'General', 'en'), 1234);
  assert.equal(typedValue('%5', 'General', 'tr'), '%5');
  assert.equal(typedValue('5%', 'General', 'tr'), 0.05);
  assert.equal(typedValue('007', '@', 'tr'), '007');
  assert.equal(typedValue('29.12.2026', 'dd/mm/yyyy', 'tr'), 46385);
  assert.deepEqual(typedValue('=topla(A1;";")', 'General', 'tr'), { formula: 'TOPLA(A1,";")' });
  assert.equal(storedFormula('=sum(a1:a2)'), 'SUM(A1:A2)');
  for (const [v, code] of [['007', 'General'], ['=x', 'General'], [46385, 'yyyy-mm-dd'], [1.25, 'General'], ["'a", 'General']] as [Value, string][]) {
    assert.equal(typedValue(editText(v, code, 'tr'), code, 'tr'), v);
  }
});

test('number formats', () => {
  assert.equal(formatValue(1234.5, '#,##0.00', 'en'), '1,234.50');
  assert.equal(formatValue(-1234.5, '"₺"#,##0.00', 'tr'), '-₺1.234,50');
  assert.equal(formatValue(12, '0.0 "kg"', 'en'), '12.0 kg');
  assert.equal(formatValue(0.256, '0%', 'en'), '26%');
  assert.equal(formatValue(46385, 'dd/mm/yyyy', 'tr'), '29.12.2026');
  assert.equal(formatValue(0.5, 'h:mm', 'tr'), '12:00');
  assert.equal(formatValue(1.5, '[h]:mm', 'tr'), '36:00');
  assert.equal(formatValue(0.1 + 0.2, 'General', 'en'), '0.3');
});
