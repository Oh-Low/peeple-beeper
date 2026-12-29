# Peeple Art Preview

A Cursor extension that draws the `uint8_t` sprite arrays in `firmware/art/art.c` as 1-bit LCD pixel art. Sizes come from the `ART_*_W` and `ART_*_H` defines in `firmware/include/art.h`, and the colors match the bench LCD.

```
python3 tools/art-preview-extension/package.py
cursor --install-extension build/peeple-art-preview-0.1.0.vsix
```

- Open the preview with the preview icon in the `art.c` editor title bar, the **Preview** link above each array, or **Peeple Art: Show Preview** from the command palette.
- Edits to `art.c` or `art.h` redraw the preview as you type.
- Moving the cursor through an array outlines the eight pixels that byte holds.
- Clicking a pixel selects its byte in `art.c`. Clicking a sprite name selects its declaration.
- Hovering inside an array shows that sprite in place.
