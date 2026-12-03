import { describe, it, expect } from 'vitest';
import { csvText } from '../csv';

describe('csvText', () => {
  it('starts with a byte-order mark and ends every row with CRLF', () => {
    expect(csvText([['a', 'b'], ['c', 'd']])).toBe('﻿a,b\r\nc,d\r\n');
  });

  it('quotes a cell holding a comma, quote or line break', () => {
    expect(csvText([['1,2', 'say "hi"', 'two\nlines']])).toBe('﻿"1,2","say ""hi""","two\nlines"\r\n');
  });

  it('puts an apostrophe before a cell a spreadsheet would run as a formula', () => {
    const row = ['=SUM(A1)', '+1', '-2', '@cmd', '\tx', '\rx', 'a=b'];
    expect(csvText([row])).toBe("﻿'=SUM(A1),'+1,'-2,'@cmd,'\tx,\"'\rx\",a=b\r\n");
  });

  it('keeps Chinese text as written', () => {
    expect(csvText([['最想種哪些植物', '其他：苔蘚']])).toBe('﻿最想種哪些植物,其他：苔蘚\r\n');
  });
});
