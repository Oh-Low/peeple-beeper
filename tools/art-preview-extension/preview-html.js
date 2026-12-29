'use strict';

const { PAPER, INK, byteColumn } = require('./sprites');

const rgb = (c) => `rgb(${c.join(',')})`;

function previewHtml({ style, script, cspSource = '' }) {
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src ${cspSource || "'self'"} 'unsafe-inline'; script-src ${cspSource || "'self'"};">
<link rel="stylesheet" href="${style}">
<title>Peeple Art</title>
</head>
<body data-paper="${rgb(PAPER)}" data-ink="${rgb(INK)}">
<header>
  <label>Zoom <input id="zoom" type="range" min="1" max="8" step="1"></label>
  <output id="zoom-value" for="zoom"></output>
  <label><input id="dark" type="checkbox"> Dark mode</label>
  <span id="count"></span>
  <span id="readout"></span>
</header>
<main id="gallery"></main>
<script src="${script}"></script>
</body>
</html>`;
}

function spritesMessage(sprites) {
  return {
    type: 'sprites',
    sprites: sprites.map((s) => ({
      name: s.name,
      width: s.width,
      height: s.height,
      warning: s.warning,
      pixels: s.pixels.toString('base64'),
    })),
  };
}

function focusMessage(hit, scroll) {
  if (!hit) return { type: 'focus', name: null };
  const { sprite, column } = hit;
  const at = column >= 0 ? byteColumn(sprite.width, column) : null;
  const mark = at && at.y < sprite.height ? { ...at, rows: Math.min(8, sprite.height - at.y) } : null;
  return { type: 'focus', name: sprite.name, mark, scroll };
}

module.exports = { previewHtml, spritesMessage, focusMessage };
