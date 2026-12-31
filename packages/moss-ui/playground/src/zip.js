// A zip of text files, stored without compression.
const CRC = Uint32Array.from({ length: 256 }, (_, n) => { for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ (n >>> 1) : n >>> 1; return n; });
const crc32 = (bytes) => { let c = ~0; for (const b of bytes) c = CRC[(c ^ b) & 255] ^ (c >>> 8); return ~c >>> 0; };

function record(size, fields) {
  const v = new DataView(new ArrayBuffer(size));
  for (const [at, bits, value] of fields) v['setUint' + bits](at, value, true);
  return new Uint8Array(v.buffer);
}

/** `texts` maps a path to its text; `top` is the folder they unpack into. */
export function zip(texts, top, now = new Date()) {
  const time = now.getHours() << 11 | now.getMinutes() << 5 | now.getSeconds() >> 1;
  const date = now.getFullYear() - 1980 << 9 | now.getMonth() + 1 << 5 | now.getDate();
  const files = [], index = []; let at = 0, indexSize = 0;
  for (const [path, text] of Object.entries(texts)) {
    const name = new TextEncoder().encode(top + '/' + path), body = new TextEncoder().encode(text);
    // Shared by a file's own header and its entry in the index: version, the UTF-8 name flag, method 0, time, sizes.
    const shared = (o) => [[o, 16, 20], [o + 2, 16, 0x800], [o + 6, 16, time], [o + 8, 16, date], [o + 10, 32, crc32(body)], [o + 14, 32, body.length], [o + 18, 32, body.length], [o + 22, 16, name.length]];
    files.push(record(30, [[0, 32, 0x04034b50], ...shared(4)]), name, body);
    index.push(record(46, [[0, 32, 0x02014b50], [4, 16, 20], ...shared(6), [42, 32, at]]), name);
    at += 30 + name.length + body.length; indexSize += 46 + name.length;
  }
  const count = Object.keys(texts).length;
  const end = record(22, [[0, 32, 0x06054b50], [8, 16, count], [10, 16, count], [12, 32, indexSize], [16, 32, at]]);
  return new Blob([...files, ...index, end], { type: 'application/zip' });
}
