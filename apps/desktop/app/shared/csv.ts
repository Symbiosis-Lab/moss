/**
 * The one CSV writer for every spreadsheet the app hands out: UTF-8 with a
 * byte-order mark so Excel reads Chinese correctly, CRLF lines, RFC 4180
 * quoting, and an apostrophe before a cell a spreadsheet would run as a
 * formula (quoting alone does not stop Excel).
 */
const FORMULA_LEAD = /^[=+\-@\t\r]/;

function cell(value: string): string {
  const safe = FORMULA_LEAD.test(value) ? `'${value}` : value;
  return /[",\r\n]/.test(safe) ? `"${safe.replace(/"/g, '""')}"` : safe;
}

export function csvText(rows: readonly (readonly string[])[]): string {
  return '﻿' + rows.map((row) => row.map(cell).join(',') + '\r\n').join('');
}

/** Save through a Blob download: the frontend bundle has no Tauri dialog plugin. */
export function downloadCsv(fileName: string, rows: readonly (readonly string[])[]): void {
  const url = URL.createObjectURL(new Blob([csvText(rows)], { type: 'text/csv;charset=utf-8' }));
  const a = document.createElement('a');
  a.href = url;
  a.download = fileName;
  document.body.appendChild(a);
  a.click();
  a.remove();
  URL.revokeObjectURL(url);
}
