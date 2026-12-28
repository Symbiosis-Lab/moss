// csv-text.test.ts — the tokenizer reads the same vectors as moss-core's `read_table`,
// and every edit function changes only the bytes it names.

import { describe, test, expect } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import {
  detectDelimiter, readCsv, setCell, insertRow, deleteRow, insertColumn, deleteColumn, pasteBlock,
  type CsvChange,
} from '../csv-text';

const vectors: Array<{ name: string; text: string; delimiter: string; rows: string[][]; unclosed: number | null }> =
  JSON.parse(readFileSync(resolve(__dirname, '../../../../../../crates/moss-core/tests/fixtures/csv-read.vectors.json'), 'utf8'));

/** Apply changes made from `text`, as CodeMirror does: all in the coordinates of the original. */
function apply(text: string, changes: CsvChange[]): string {
  let out = text;
  for (const c of [...changes].sort((x, y) => y.from - x.from)) out = out.slice(0, c.from) + (c.insert ?? '') + out.slice(c.to ?? c.from);
  return out;
}

describe('readCsv against the shared vectors', () => {
  for (const v of vectors) {
    test(v.name, () => {
      const t = readCsv(v.text, v.delimiter);
      expect(t.rows.map((r) => r.cells.map((c) => c.value))).toEqual(v.rows);
      expect(t.unclosedQuote).toBe(v.unclosed);
      for (const r of t.rows) for (const c of r.cells) expect(c.from).toBeLessThanOrEqual(c.to);
    });
  }
});

describe('offsets', () => {
  test('a BOM stays in the text and outside the first cell', () => {
    const t = readCsv('﻿a,b\n');
    expect(t.rows[0].cells[0]).toMatchObject({ from: 1, to: 2, value: 'a' });
  });
  test('a quoted cell spans its quotes', () => {
    const t = readCsv('x,"a, b"\n');
    expect(t.rows[0].cells[1]).toMatchObject({ from: 2, to: 8, quoted: true, value: 'a, b' });
  });
  test('CRLF rows end before the line break and `end` is past it', () => {
    const t = readCsv('a,b\r\nc,d\r\n');
    expect(t.eol).toBe('\r\n');
    expect(t.rows[0]).toMatchObject({ from: 0, to: 3, end: 5 });
  });
});

describe('detectDelimiter', () => {
  test('semicolon only when the first line has ; and no comma', () => {
    expect(detectDelimiter('a;b\n1,2')).toBe(';');
    expect(detectDelimiter('a;b,c\n')).toBe(',');
    expect(detectDelimiter('a\n')).toBe(',');
    expect(detectDelimiter('')).toBe(',');
  });
});

describe('setCell', () => {
  const sheet = '﻿email;name;note\r\nada@example.org;"Lovelace; Ada";x;extra\r\nben@example.org;"two\r\nlines"\r\ncarla@example.org\r\n';
  test('a one-cell edit changes only that cell on a spreadsheet export', () => {
    const t = readCsv(sheet);
    const out = apply(sheet, setCell(t, 0, 0, 'mail'));
    expect(out).toBe(sheet.replace('email', 'mail'));
    const out2 = apply(sheet, setCell(t, 1, 1, 'Ada; L'));
    expect(out2).toBe(sheet.replace('"Lovelace; Ada"', '"Ada; L"'));
    const out3 = apply(sheet, setCell(t, 1, 3, 'more'));
    expect(out3).toBe(sheet.replace(';extra', ';more'));
  });
  test('quotes only when needed, keeps existing quotes', () => {
    const t = readCsv('a,"b",c\n');
    expect(apply(t.text, setCell(t, 0, 0, 'x,y'))).toBe('"x,y","b",c\n');
    expect(apply(t.text, setCell(t, 0, 1, 'plain'))).toBe('a,"plain",c\n');
    expect(apply(t.text, setCell(t, 0, 2, 'say "hi"'))).toBe('a,"b","say ""hi"""\n');
    expect(apply(t.text, setCell(t, 0, 2, 'two\nlines'))).toBe('a,"b","two\nlines"\n');
  });
  test('editing a ghost cell pads the row, and clearing a ghost is a no-op', () => {
    const t = readCsv('a,b,c\n1\n');
    expect(apply(t.text, setCell(t, 1, 2, 'z'))).toBe('a,b,c\n1,,z\n');
    expect(setCell(t, 1, 2, '')).toEqual([]);
  });
  test('an unchanged value makes no change', () => {
    const t = readCsv('a,b\n');
    expect(setCell(t, 0, 0, 'a')).toEqual([]);
  });
  test('a CRLF document edits correctly', () => {
    const t = readCsv('a,b\r\n1,2\r\n');
    expect(apply(t.text, setCell(t, 1, 1, '9'))).toBe('a,b\r\n1,9\r\n');
  });
});

describe('rows', () => {
  test('insert above, between and at the end uses the file line ending and header width', () => {
    const t = readCsv('a,b,c\r\n1,2,3\r\n');
    expect(apply(t.text, insertRow(t, 1))).toBe('a,b,c\r\n,,\r\n1,2,3\r\n');
    expect(apply(t.text, insertRow(t, 2))).toBe('a,b,c\r\n1,2,3\r\n,,\r\n');
  });
  test('appending after an unterminated last row keeps the missing final newline', () => {
    const t = readCsv('a,b\n1,2');
    expect(apply(t.text, insertRow(t, 2))).toBe('a,b\n1,2\n,');
  });
  test('delete a row, and the last unterminated row takes its preceding break', () => {
    const t = readCsv('a,b\n1,2\n3,4');
    expect(apply(t.text, deleteRow(t, 1))).toBe('a,b\n3,4');
    expect(apply(t.text, deleteRow(t, 2))).toBe('a,b\n1,2');
  });
});

describe('columns', () => {
  test('insert left, right and at the end; ragged short rows are left alone', () => {
    const t = readCsv('a,b\n1\n3,4\n');
    expect(apply(t.text, insertColumn(t, 1))).toBe('a,,b\n1\n3,,4\n');
    expect(apply(t.text, insertColumn(t, 2))).toBe('a,b,\n1\n3,4,\n');
  });
  test('a blank line is not turned into delimiters', () => {
    const t = readCsv('a,b\n\n1,2\n');
    expect(apply(t.text, insertColumn(t, 1))).toBe('a,,b\n\n1,,2\n');
  });
  test('delete a column, first, middle and last, quoted cells whole', () => {
    const t = readCsv('a,"b,x",c\n1,2,3\n');
    expect(apply(t.text, deleteColumn(t, 0))).toBe('"b,x",c\n2,3\n');
    expect(apply(t.text, deleteColumn(t, 1))).toBe('a,c\n1,3\n');
    expect(apply(t.text, deleteColumn(t, 2))).toBe('a,"b,x"\n1,2\n');
  });
  test('deleting the only column empties it', () => {
    const t = readCsv('a\nb\n');
    expect(apply(t.text, deleteColumn(t, 0))).toBe('\n\n');
  });
});

describe('pasteBlock', () => {
  test('a TSV block fills from the cell, padding short rows and adding rows', () => {
    const t = readCsv('a,b,c\n1\n');
    const out = apply(t.text, pasteBlock(t, 1, 1, 'x\ty\nz\tw\n'));
    expect(out).toBe('a,b,c\n1,x,y\n,z,w\n');
  });
  test('quoted TSV cells keep their line breaks', () => {
    const t = readCsv('a,b\n');
    expect(apply(t.text, pasteBlock(t, 0, 0, '"p\nq"\tr'))).toBe('"p\nq",r\n');
  });
  test('a column of lines fills down', () => {
    const t = readCsv('email\nx\n');
    expect(apply(t.text, pasteBlock(t, 1, 0, 'a@e.org\nb@e.org\nc@e.org\n'))).toBe('email\na@e.org\nb@e.org\nc@e.org\n');
  });
  test('a value holding the delimiter is quoted', () => {
    const t = readCsv('a;b\n1;2\n');
    expect(apply(t.text, pasteBlock(t, 1, 0, 'p;q\tr'))).toBe('a;b\n"p;q";r\n');
  });
});
