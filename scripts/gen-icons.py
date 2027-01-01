#!/usr/bin/env python3
"""Generates the DayPlan PWA icons (stdlib only): web/public/icons/*.png.

Rounded-square indigo gradient with a white checkmark, antialiased with signed distance fields.
The "maskable" variant is full-bleed with a smaller glyph so it survives platform masks.
Run `python3 scripts/gen-icons.py`; the PNGs are committed, so this is only needed to change the design.
"""
import math
import struct
import zlib
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "web" / "public" / "icons"
TOP = (99, 102, 241)  # indigo-500
BOTTOM = (67, 56, 202)  # indigo-700
# Checkmark in a 32x32 design space (same shape as favicon.svg).
CHECK = [(9.0, 17.0), (14.0, 22.0), (23.0, 11.0)]
STROKE = 3.2


def seg_dist(px, py, a, b):
    ax, ay = a
    bx, by = b
    dx, dy = bx - ax, by - ay
    t = max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)))
    return math.hypot(px - (ax + t * dx), py - (ay + t * dy))


def round_rect_sd(px, py, size, radius):
    """Signed distance to a rounded square filling [0,size]^2 (negative inside)."""
    h = size / 2.0
    qx = abs(px - h) - (h - radius)
    qy = abs(py - h) - (h - radius)
    outside = math.hypot(max(qx, 0.0), max(qy, 0.0))
    return outside + min(max(qx, qy), 0.0) - radius


def render(size, *, rounded, glyph_scale):
    s = size / 32.0
    radius = 7.0 * s
    pts = [
        ((16.0 + (x - 16.0) * glyph_scale) * s, (16.0 + (y - 16.0) * glyph_scale) * s)
        for x, y in CHECK
    ]
    half = STROKE * glyph_scale * s / 2.0
    rows = []
    for y in range(size):
        row = bytearray([0])  # PNG filter type 0
        t = y / (size - 1)
        base = tuple(TOP[i] + (BOTTOM[i] - TOP[i]) * t for i in range(3))
        for x in range(size):
            px, py = x + 0.5, y + 0.5
            bg = 1.0 if not rounded else max(0.0, min(1.0, 0.5 - round_rect_sd(px, py, size, radius)))
            d = min(seg_dist(px, py, pts[0], pts[1]), seg_dist(px, py, pts[1], pts[2]))
            g = max(0.0, min(1.0, 0.5 - (d - half)))
            row += bytes(
                [round(base[0] + (255 - base[0]) * g), round(base[1] + (255 - base[1]) * g),
                 round(base[2] + (255 - base[2]) * g), round(255 * bg)]
            )
        rows.append(bytes(row))
    return b"".join(rows)


def png(size, raw):
    def chunk(tag, data):
        body = tag + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    specs = [
        ("icon-192.png", 192, True, 1.1),
        ("icon-512.png", 512, True, 1.1),
        ("icon-maskable-512.png", 512, False, 0.75),
        ("apple-touch-icon.png", 180, False, 0.95),  # iOS applies its own rounding
        ("favicon-32.png", 32, True, 1.1),
    ]
    for name, size, rounded, scale in specs:
        data = png(size, render(size, rounded=rounded, glyph_scale=scale))
        (OUT / name).write_bytes(data)
        print(f"{name}: {len(data)} bytes")


if __name__ == "__main__":
    main()
