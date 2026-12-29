'use strict';

const test = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const path = require('path');
const { parseSprites, findHeader, locate, byteIndex, byteColumn, toPng } = require('./sprites');

const artC = path.resolve(__dirname, '../../firmware/art/art.c');
const source = fs.readFileSync(artC, 'utf8');
const sprites = parseSprites(source, fs.readFileSync(findHeader(artC, source), 'utf8'));

test('reads every array in art.c with its declared size', () => {
  const declared = [...source.matchAll(/uint8_t (\w+)\[/g)].map((m) => m[1]);
  assert.deepStrictEqual(sprites.map((s) => s.name), declared);
  for (const s of sprites) assert.strictEqual(s.warning, null, s.name);
});

test('bit 0 is the top of each 8-row page', () => {
  const [s] = parseSprites('const uint8_t a[A_LEN] = {0x01, 0x00, 0x00, 0x02}; // 0xff', '#define A_W 2\n#define A_H 10\n');
  const on = [...s.pixels].flatMap((p, i) => (p ? [[i % 2, Math.floor(i / 2)]] : []));
  assert.deepStrictEqual(on, [[0, 0], [1, 9]]);
  assert.strictEqual(s.warning, null);
});

test('maps between source bytes and pixels', () => {
  const s = sprites[0];
  const index = byteIndex(s.width, 1, s.height - 1);
  const [from, to] = s.ranges[index];
  assert.match(source.slice(from, to), /^0x[0-9a-f]+$/i);
  assert.strictEqual(locate(sprites, from + 2).column, index);
  assert.deepStrictEqual(byteColumn(s.width, index), { x: 1, y: (s.height - 1) & ~7 });
  assert.strictEqual(locate(sprites, 0), null);
});

test('reports malformed and short arrays and skips unsized ones', () => {
  const text = 'const uint8_t a[] = {0x, 1};\nconst uint8_t b[] = {1};\nconst uint8_t c[] = {1};';
  const [a, b, ...rest] = parseSprites(text, '#define A_W 2\n#define A_H 8\n#define B_W 3\n#define B_H 8\n');
  assert.match(a.warning, /not a byte/);
  assert.strictEqual(b.warning, '1 of 3 bytes');
  assert.deepStrictEqual(rest, []);
});

test('encodes a PNG at the requested scale', () => {
  const png = toPng(sprites[0], 2);
  assert.strictEqual(png.readUInt32BE(16), sprites[0].width * 2);
  assert.strictEqual(png.readUInt32BE(20), sprites[0].height * 2);
  const ihdr = png.subarray(12, 29);
  assert.strictEqual(png.readUInt32BE(29), require('zlib').crc32(ihdr) >>> 0);
});
