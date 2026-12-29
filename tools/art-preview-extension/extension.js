'use strict';

const vscode = require('vscode');
const fs = require('fs');
const path = require('path');
const { parseSprites, findHeader, locate, byteIndex, toPng } = require('./sprites');
const { previewHtml, spritesMessage, focusMessage } = require('./preview-html');

const SELECTOR = { pattern: '**/art.c' };
const COMMAND = 'peepleArt.showPreview';

const isArt = (uri) => uri && uri.scheme === 'file' && path.basename(uri.fsPath) === 'art.c';

function headerText(headerPath) {
  if (!headerPath) return '';
  const open = vscode.workspace.textDocuments.find((d) => d.uri.fsPath === headerPath);
  if (open) return open.getText();
  try {
    return fs.readFileSync(headerPath, 'utf8');
  } catch {
    return '';
  }
}

function activate(context) {
  const cache = new Map();
  const lenses = new vscode.EventEmitter();
  let preview = null;

  function load(doc) {
    const key = doc.uri.toString();
    const hit = cache.get(key);
    if (hit && hit.version === doc.version && hit.header === headerText(hit.headerPath)) return hit;
    const source = doc.getText();
    const headerPath = findHeader(doc.uri.fsPath, source);
    const header = headerText(headerPath);
    const entry = { version: doc.version, headerPath, header, sprites: parseSprites(source, header) };
    cache.set(key, entry);
    return entry;
  }

  const range = (doc, from, to) => new vscode.Range(doc.positionAt(from), doc.positionAt(to));

  const shows = (editor) => editor.document.uri.toString() === preview.uri.toString();

  function follow(editor) {
    if (!preview || !shows(editor)) return;
    const { sprites } = load(editor.document);
    const hit = locate(sprites, editor.document.offsetAt(editor.selection.active));
    const name = hit?.sprite.name ?? null;
    preview.focus = focusMessage(hit, name !== preview.focus.name);
    preview.panel.webview.postMessage(preview.focus);
  }

  function refresh() {
    if (!preview) return;
    preview.doc = vscode.workspace.textDocuments.find((d) => d.uri.toString() === preview.uri.toString()) ?? preview.doc;
    preview.panel.webview.postMessage(spritesMessage(load(preview.doc).sprites));
    const editor = vscode.window.visibleTextEditors.find(shows);
    if (editor && !preview.pending) follow(editor);
  }

  async function reveal({ name, x, y }) {
    const doc = (preview.doc = await vscode.workspace.openTextDocument(preview.uri));
    const sprite = load(doc).sprites.find((s) => s.name === name);
    if (!sprite) return;
    const byte = x === undefined ? null : sprite.ranges[byteIndex(sprite.width, x, y)];
    const nameAt = doc.getText().indexOf(name, sprite.start);
    const target = byte ? range(doc, ...byte) : range(doc, nameAt, nameAt + name.length);
    const existing = vscode.window.visibleTextEditors.find(shows);
    const column = existing ? existing.viewColumn : vscode.ViewColumn.One;
    const editor = await vscode.window.showTextDocument(doc, { viewColumn: column });
    editor.selection = new vscode.Selection(target.start, target.end);
    editor.revealRange(target, vscode.TextEditorRevealType.InCenterIfOutsideViewport);
    follow(editor);
  }

  async function sourceUri() {
    const active = vscode.window.activeTextEditor?.document.uri;
    if (isArt(active)) return active;
    if (preview) return preview.uri;
    const [found] = await vscode.workspace.findFiles('**/firmware/art/art.c', '**/node_modules/**', 1);
    return found;
  }

  async function showPreview(name) {
    const uri = await sourceUri();
    if (!uri) {
      vscode.window.showWarningMessage('Open firmware/art/art.c to preview Peeple art.');
      return;
    }
    const doc = await vscode.workspace.openTextDocument(uri);
    if (preview && preview.uri.toString() !== uri.toString()) preview.panel.dispose();
    if (preview) {
      preview.panel.reveal(undefined, true);
      focusNamed(name);
      return;
    }

    const media = vscode.Uri.joinPath(context.extensionUri, 'media');
    const panel = vscode.window.createWebviewPanel(
      'peepleArt',
      'Peeple Art',
      { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true },
      { enableScripts: true, retainContextWhenHidden: true, localResourceRoots: [media] },
    );
    const { headerPath } = load(doc);
    const watcher = headerPath ? vscode.workspace.createFileSystemWatcher(new vscode.RelativePattern(path.dirname(headerPath), path.basename(headerPath))) : null;
    const onHeader = () => changed();
    watcher?.onDidChange(onHeader);
    watcher?.onDidCreate(onHeader);
    watcher?.onDidDelete(onHeader);

    preview = { uri, doc, panel, focus: { type: 'focus', name: null }, pending: typeof name === 'string' ? name : null };
    panel.onDidDispose(() => {
      watcher?.dispose();
      if (preview?.panel === panel) preview = null;
    });
    panel.webview.onDidReceiveMessage((msg) => {
      if (msg.type === 'ready') {
        const pending = preview.pending;
        refresh();
        preview.pending = null;
        if (pending) focusNamed(pending);
        else panel.webview.postMessage({ ...preview.focus, scroll: true });
      }
      if (msg.type === 'reveal') reveal(msg);
    });
    const asset = (file) => panel.webview.asWebviewUri(vscode.Uri.joinPath(media, file));
    panel.webview.html = previewHtml({ style: asset('preview.css'), script: asset('preview.js'), cspSource: panel.webview.cspSource });
  }

  function focusNamed(name) {
    const sprite = typeof name === 'string' && load(preview.doc).sprites.find((s) => s.name === name);
    if (!sprite) return;
    preview.focus = focusMessage({ sprite, column: -1 }, true);
    preview.panel.webview.postMessage(preview.focus);
  }

  let timer;
  function changed(uri) {
    if (uri && !isArt(uri) && ![...cache.values()].some((c) => c.headerPath === uri.fsPath)) return;
    clearTimeout(timer);
    timer = setTimeout(() => {
      lenses.fire();
      refresh();
    }, 150);
  }

  function provideHover(doc, position) {
    const hit = locate(load(doc).sprites, doc.offsetAt(position));
    if (!hit) return null;
    const { sprite, column } = hit;
    const scale = Math.max(1, Math.min(4, Math.floor(256 / Math.max(sprite.width, sprite.height))));
    const hover = new vscode.MarkdownString();
    hover.appendCodeblock(`${sprite.name}  ${sprite.width}×${sprite.height}`, 'text');
    hover.appendMarkdown(`![${sprite.name}](data:image/png;base64,${toPng(sprite, scale).toString('base64')})`);
    if (sprite.warning) hover.appendMarkdown('\n\n').appendText(sprite.warning);
    const span = column >= 0 ? range(doc, ...sprite.ranges[column]) : range(doc, sprite.start, sprite.end);
    return new vscode.Hover(hover, span);
  }

  function provideCodeLenses(doc) {
    return load(doc).sprites.map((s) => {
      const title = `Preview ${s.width}×${s.height}`;
      return new vscode.CodeLens(range(doc, s.start, s.start), { title, command: COMMAND, arguments: [s.name] });
    });
  }

  context.subscriptions.push(
    lenses,
    { dispose: () => clearTimeout(timer) },
    vscode.commands.registerCommand(COMMAND, showPreview),
    vscode.languages.registerHoverProvider(SELECTOR, { provideHover }),
    vscode.languages.registerCodeLensProvider(SELECTOR, { provideCodeLenses, onDidChangeCodeLenses: lenses.event }),
    vscode.window.onDidChangeTextEditorSelection((e) => follow(e.textEditor)),
    vscode.workspace.onDidChangeTextDocument((e) => {
      if (e.contentChanges.length && /\.[ch]$/.test(e.document.uri.fsPath)) changed(e.document.uri);
    }),
    vscode.workspace.onDidCloseTextDocument((doc) => cache.delete(doc.uri.toString())),
  );
}

module.exports = { activate };
