'use strict';

const vscode = acquireVsCodeApi();
const state = { zoom: 3, dark: false, ...vscode.getState() };
const { paper, ink } = document.body.dataset;
const gallery = document.getElementById('gallery');
const zoom = document.getElementById('zoom');
const zoomValue = document.getElementById('zoom-value');
const dark = document.getElementById('dark');
const count = document.getElementById('count');
const readout = document.getElementById('readout');
const cards = new Map();
let focus = { name: null };

document.body.style.setProperty('--paper', paper);
document.body.style.setProperty('--ink', ink);

function el(tag, className) {
  const node = document.createElement(tag);
  node.className = className;
  return node;
}

function pixelAt(event, sprite) {
  const box = event.currentTarget.getBoundingClientRect();
  const x = Math.floor(((event.clientX - box.left) / box.width) * sprite.width);
  const y = Math.floor(((event.clientY - box.top) / box.height) * sprite.height);
  return { x: Math.min(x, sprite.width - 1), y: Math.min(y, sprite.height - 1) };
}

function createCard(name) {
  const card = { root: el('section', 'sprite') };
  card.name = el('button', 'name');
  card.name.textContent = name;
  card.name.title = 'Go to array';
  card.name.addEventListener('click', () => vscode.postMessage({ type: 'reveal', name }));
  card.size = el('span', 'size');
  const lcd = el('div', 'lcd');
  const glass = el('div', 'glass');
  card.canvas = el('canvas', '');
  card.canvas.addEventListener('click', (e) => vscode.postMessage({ type: 'reveal', name, ...pixelAt(e, card.sprite) }));
  card.canvas.addEventListener('mousemove', (e) => {
    const { x, y } = pixelAt(e, card.sprite);
    readout.textContent = `${name} ${x},${y}`;
  });
  card.canvas.addEventListener('mouseleave', () => (readout.textContent = ''));
  card.mark = el('div', 'mark');
  card.mark.hidden = true;
  card.warning = el('span', 'warning');
  glass.append(card.canvas, card.mark);
  lcd.append(glass);
  card.root.append(card.name, lcd, card.size, card.warning);
  return card;
}

function paint(card) {
  const { width, height, pixels } = card.sprite;
  const bits = atob(pixels);
  card.canvas.width = width;
  card.canvas.height = height;
  card.canvas.style.setProperty('--w', `${width}px`);
  card.canvas.style.setProperty('--h', `${height}px`);
  const ctx = card.canvas.getContext('2d');
  ctx.fillStyle = state.dark ? ink : paper;
  ctx.fillRect(0, 0, width, height);
  ctx.fillStyle = state.dark ? paper : ink;
  ctx.beginPath();
  for (let i = 0; i < bits.length; i++) {
    if (bits.charCodeAt(i)) ctx.rect(i % width, Math.floor(i / width), 1, 1);
  }
  ctx.fill();
}

function render(sprites) {
  const keep = new Set(sprites.map((s) => s.name));
  for (const [name, card] of cards) {
    if (!keep.has(name)) {
      card.root.remove();
      cards.delete(name);
    }
  }
  sprites.forEach((sprite, i) => {
    let card = cards.get(sprite.name);
    if (!card) cards.set(sprite.name, (card = createCard(sprite.name)));
    if (gallery.children[i] !== card.root) gallery.insertBefore(card.root, gallery.children[i] ?? null);
    card.sprite = sprite;
    card.size.textContent = `${sprite.width} × ${sprite.height}`;
    card.warning.textContent = sprite.warning ?? '';
    card.warning.hidden = !sprite.warning;
    paint(card);
  });
  count.textContent = sprites.length ? `${sprites.length} sprites` : 'No sprite arrays found';
  showFocus(false);
}

function showFocus(scroll) {
  for (const [name, card] of cards) {
    const active = name === focus.name;
    card.root.classList.toggle('active', active);
    const mark = active && focus.mark;
    card.mark.hidden = !mark;
    if (mark) {
      Object.assign(card.mark.style, {
        left: `${mark.x * state.zoom}px`,
        top: `${mark.y * state.zoom}px`,
        width: `${state.zoom}px`,
        height: `${mark.rows * state.zoom}px`,
      });
    }
    if (active && scroll) card.root.scrollIntoView({ block: 'nearest' });
  }
}

function applyView() {
  state.zoom = Number(zoom.value);
  state.dark = dark.checked;
  document.body.style.setProperty('--zoom', state.zoom);
  document.body.style.setProperty('--pad', `${state.zoom * 2}px`);
  document.body.classList.toggle('dark', state.dark);
  zoomValue.textContent = `${state.zoom}×`;
  for (const card of cards.values()) paint(card);
  showFocus(false);
  vscode.setState(state);
}

zoom.value = state.zoom;
dark.checked = state.dark;
zoom.addEventListener('input', applyView);
dark.addEventListener('change', applyView);
applyView();

window.addEventListener('message', ({ data }) => {
  if (data.type === 'sprites') render(data.sprites);
  if (data.type === 'focus') {
    focus = data;
    showFocus(data.scroll);
  }
});

vscode.postMessage({ type: 'ready' });
