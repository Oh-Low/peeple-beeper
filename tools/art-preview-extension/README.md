# Peeple Art Preview

A Cursor extension that draws the pictures in `core/src/art.rs` as they look on the pager's screen. The colors match the bench.

```
python3 tools/art-preview-extension/package.py
cursor --install-extension build/peeple-art-preview-0.2.0.vsix
```

- Open the preview with the preview icon in the `art.rs` editor title bar, the **Preview** link above each picture, or **Peeple Art: Show Preview** from the command palette.
- Edits to `art.rs` redraw the preview as you type.
- Moving the cursor through a picture outlines the eight pixels that byte holds.
- Clicking a pixel selects its byte in `art.rs`. Clicking a picture's name selects its declaration.
- Hovering inside a picture shows that picture in place.
