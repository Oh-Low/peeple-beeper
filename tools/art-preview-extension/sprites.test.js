'use strict';

const test = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const path = require('path');
const { parseSprites, locate, byteIndex, byteColumn, toPng } = require('./sprites');

const source = fs.readFileSync(path.resolve(__dirname, '../../core/src/art.rs'), 'utf8');
const sprites = parseSprites(source);
const picture = (name, width, height, bits) =>
  `pub static ${name}: Picture = Picture {\n    width: ${width},\n    height: ${height},\n    bits: &[${bits}],\n};\n`;

test('reads every picture in art.rs with its size', () => {
  const declared = [...source.matchAll(/pub static (\w+)/g)].map((m) => m[1]);
  assert.ok(declared.length > 10);
  assert.deepStrictEqual(sprites.map((s) => s.name), declared);
  for (const s of sprites) assert.strictEqual(s.warning, null, s.name);
});

test('bit 0 is the top of each 8-row page', () => {
  const [s] = parseSprites(`${picture('A', 2, 10, '0x01, 0x00, 0x00, 0x02')} // 0xff`);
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

test('reports malformed and short pictures and skips ones with no size', () => {
  const [a, b, ...rest] = parseSprites(picture('A', 2, 8, '0x, 1') + picture('B', 3, 8, '1') + picture('C', 0, 8, '1'));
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
