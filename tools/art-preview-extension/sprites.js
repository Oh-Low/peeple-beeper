'use strict';

const fs = require('fs');
const path = require('path');
const zlib = require('zlib');

const PAPER = [207, 212, 192];
const INK = [28, 34, 24];
const MAX_SIDE = 1024;

function blankComments(text) {
  return text.replace(/\/\*[\s\S]*?(?:\*\/|$)|\/\/[^\n]*/g, (m) => m.replace(/[^\n]/g, ' '));
}

function cInteger(token) {
  const m = /^(0[xX][0-9a-fA-F]+|0[bB][01]+|\d+)[uUlL]*$/.exec(token);
  return m ? Number(m[1]) : null;
}

function readDefines(text, into = new Map()) {
  for (const m of blankComments(text).matchAll(/^[ \t]*#[ \t]*define[ \t]+(\w+)[ \t]+(.+)$/gm)) {
    into.set(m[1], m[2].trim());
  }
  return into;
}

function dimension(defines, name) {
  let raw = defines.get(name);
  for (let depth = 0; raw !== undefined && depth < 8; depth++) {
    raw = raw.replace(/^\(\s*(.*?)\s*\)$/, '$1');
    const value = cInteger(raw);
    if (value !== null) return value > 0 && value <= MAX_SIDE ? value : null;
    raw = defines.get(raw);
  }
  return null;
}

function findDimensions(defines, name, length) {
  const tags = [name.toUpperCase()];
  const lenTag = /^(\w+)_LEN$/.exec(length);
  if (lenTag) tags.unshift(lenTag[1]);
  const expr = defines.get(length) ?? length;
  for (const m of expr.matchAll(/\b(\w+)_W\b/g)) tags.push(m[1]);
  for (const tag of tags) {
    const width = dimension(defines, `${tag}_W`);
    const height = dimension(defines, `${tag}_H`);
    if (width && height) return { width, height };
  }
  return null;
}

function parseBytes(body, base) {
  const bytes = [];
  const ranges = [];
  let error = null;
  for (const m of body.matchAll(/[^,\s]+/g)) {
    const value = cInteger(m[0]);
    if (value === null || value > 255) error ??= `"${m[0]}" is not a byte`;
    bytes.push(value !== null && value <= 255 ? value : 0);
    ranges.push([base + m.index, base + m.index + m[0].length]);
  }
  return { bytes, ranges, error };
}

function byteIndex(width, x, y) {
  return (y >> 3) * width + x;
}

function byteColumn(width, index) {
  return { x: index % width, y: Math.floor(index / width) * 8 };
}

// Same page layout as display_blit_sprite in firmware/src/display.c.
function decode(bytes, width, height) {
  const pixels = Buffer.alloc(width * height);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      if ((bytes[byteIndex(width, x, y)] >> (y & 7)) & 1) pixels[y * width + x] = 1;
    }
  }
  return pixels;
}

function parseSprites(source, header = '') {
  const text = blankComments(source);
  const defines = readDefines(text, readDefines(header));
  const sprites = [];
  const decl = /\buint8_t\s+(?:const\s+)?(\w+)\s*\[([^\]]*)\]\s*=\s*\{/g;
  for (const m of text.matchAll(decl)) {
    const name = m[1];
    const size = findDimensions(defines, name, m[2].trim());
    if (!size) continue;
    const bodyStart = m.index + m[0].length;
    const close = text.indexOf('}', bodyStart);
    const bodyEnd = close < 0 ? text.length : close;
    const { bytes, ranges, error } = parseBytes(text.slice(bodyStart, bodyEnd), bodyStart);
    const expected = size.width * Math.ceil(size.height / 8);
    const count = bytes.length === expected ? null : `${bytes.length} of ${expected} bytes`;
    const lineStart = text.lastIndexOf('\n', m.index) + 1;
    sprites.push({
      name,
      ...size,
      start: lineStart,
      end: close < 0 ? text.length : close + 1,
      ranges,
      warning: error ?? count,
      pixels: decode(bytes, size.width, size.height),
    });
  }
  return sprites;
}

function findHeader(sourcePath, source) {
  const dir = path.dirname(sourcePath);
  const includes = [...blankComments(source).matchAll(/^[ \t]*#[ \t]*include[ \t]+"([^"]+)"/gm)].map((m) => m[1]);
  for (const inc of [...includes, 'art.h']) {
    for (const base of [dir, path.join(dir, '..', 'include'), path.join(dir, 'include')]) {
      const candidate = path.join(base, inc);
      if (fs.existsSync(candidate) && fs.statSync(candidate).isFile()) return candidate;
    }
  }
  return null;
}

function locate(sprites, offset) {
  const sprite = sprites.find((s) => offset >= s.start && offset <= s.end);
  if (!sprite) return null;
  const column = sprite.ranges.findIndex(([from, to]) => offset >= from && offset <= to);
  return { sprite, column };
}

function crc32(buf) {
  let crc = -1;
  for (const byte of buf) {
    crc ^= byte;
    for (let i = 0; i < 8; i++) crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1));
  }
  return ~crc >>> 0;
}

function chunk(type, data) {
  const head = Buffer.alloc(8);
  head.writeUInt32BE(data.length, 0);
  head.write(type, 4, 'ascii');
  const tail = Buffer.alloc(4);
  tail.writeUInt32BE(crc32(Buffer.concat([head.subarray(4), data])), 0);
  return Buffer.concat([head, data, tail]);
}

function toPng(sprite, scale) {
  const w = sprite.width * scale;
  const h = sprite.height * scale;
  const stride = w * 3 + 1;
  const raw = Buffer.alloc(stride * h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const on = sprite.pixels[Math.floor(y / scale) * sprite.width + Math.floor(x / scale)];
      const [r, g, b] = on ? INK : PAPER;
      raw.set([r, g, b], y * stride + 1 + x * 3);
    }
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8;
  ihdr[9] = 2;
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', zlib.deflateSync(raw)),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

module.exports = { PAPER, INK, parseSprites, findHeader, locate, byteIndex, byteColumn, toPng };
