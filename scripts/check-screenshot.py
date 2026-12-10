# SPDX-License-Identifier: MIT
# Copyright (C) 2026 Jaxxen

"""Compare a screenshot (binary PPM) with a crosshair file placed the way reticle places it.

usage: check-screenshot.py SCREENSHOT.ppm CROSSHAIR.kdl [OFFSET_X OFFSET_Y]
                           [--center down-right|up-left]
                           [--background HIDDEN.ppm | --same OTHER.ppm]

Without --background, the screenshot must show the crosshair over a uniform background,
and every pixel is checked: crosshair pixels must match their color blended over the
background, the rest must be background. With --background, a screenshot of the same scene
with the crosshair hidden is the background, and only the area around the center is
checked. When the crosshair is not where it should be, the nearby position it is at is
reported. Exits with status 1 when anything differs.

--same only compares the area around the center of two screenshots, to tell whether the
screen has stopped changing there.

The crosshair file must be laid out the way reticle writes it: one node per line, palette
entries on their own lines and the grid as a multi-line string.
"""

import argparse
import re
import sys
from pathlib import Path

MARGIN = 16


def read_ppm(path):
    data = Path(path).read_bytes()
    fields, i = [], 0
    while len(fields) < 4:
        while data[i : i + 1].isspace():
            i += 1
        if data[i : i + 1] == b"#":
            i = data.index(b"\n", i)
            continue
        j = i
        while not data[j : j + 1].isspace():
            j += 1
        fields.append(data[i:j])
        i = j
    if fields[0] != b"P6" or fields[3] != b"255":
        sys.exit(f"{path}: not an 8-bit binary PPM")
    width, height = int(fields[1]), int(fields[2])
    return width, height, data[i + 1 : i + 1 + width * height * 3]


def read_crosshair(path):
    scale, palette, rows, grid = 1, {}, [], False
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        text = line.strip()
        if grid:
            if text == '"""':
                grid = False
            else:
                rows.append(text)
        elif text.startswith("scale "):
            scale = int(text.split()[1])
        elif text == 'pixels """':
            grid = True
        elif entry := re.fullmatch(r'(?:"(.)"|(\w)) "(#[0-9a-fA-F]+)"', text):
            palette[entry[1] or entry[2]] = hex_color(entry[3])
    if not rows:
        sys.exit(f"{path}: no pixels grid laid out the way reticle writes it")
    return scale, palette, rows


def hex_color(text):
    text = text.lstrip("#")
    if len(text) in (3, 4):
        text = "".join(c * 2 for c in text)
    if len(text) == 6:
        text += "ff"
    return tuple(int(text[k : k + 2], 16) for k in range(0, 8, 2))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("screenshot")
    parser.add_argument("crosshair")
    parser.add_argument("offset_x", nargs="?", type=int, default=0)
    parser.add_argument("offset_y", nargs="?", type=int, default=0)
    parser.add_argument(
        "--center", choices=["down-right", "up-left"], default="down-right"
    )
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--background")
    group.add_argument("--same")
    args = parser.parse_args()

    width, height, pixels = read_ppm(args.screenshot)
    scale, palette, rows = read_crosshair(args.crosshair)
    span_x, span_y = len(rows[0]) * scale, len(rows) * scale
    lean = 1 if args.center == "down-right" else 0
    left = (width - span_x + lean) // 2 + args.offset_x
    top = (height - span_y + lean) // 2 + args.offset_y

    def at(image, x, y):
        k = (y * width + x) * 3
        return tuple(image[k : k + 3])

    def area(dx=0, dy=0):
        return (
            max(0, left + dx - MARGIN),
            max(0, top + dy - MARGIN),
            min(width, left + dx + span_x + MARGIN),
            min(height, top + dy + span_y + MARGIN),
        )

    other = args.background or args.same
    if other:
        ow, oh, other_pixels = read_ppm(other)
        if (ow, oh) != (width, height):
            sys.exit(f"the screenshots differ in size: {width}x{height} and {ow}x{oh}")

    if args.same:
        x0, y0, x1, y1 = area()
        same = all(
            at(pixels, x, y) == at(other_pixels, x, y)
            for y in range(y0, y1)
            for x in range(x0, x1)
        )
        sys.exit(0 if same else 1)

    if args.background:
        background = lambda x, y: at(other_pixels, x, y)
        checked = area
    else:
        uniform = at(pixels, 0, 0)
        background = lambda x, y: uniform
        checked = lambda dx=0, dy=0: (0, 0, width, height)

    def mismatches(dx, dy, report=0, limit=None):
        wrong = 0
        x0, y0, x1, y1 = checked(dx, dy)
        for y in range(y0, y1):
            for x in range(x0, x1):
                cx, cy = x - left - dx, y - top - dy
                expected = background(x, y)
                if 0 <= cx < span_x and 0 <= cy < span_y:
                    key = rows[cy // scale][cx // scale]
                    if key != ".":
                        *rgb, alpha = palette[key]
                        expected = tuple(
                            round((c * alpha + b * (255 - alpha)) / 255)
                            for c, b in zip(rgb, expected)
                        )
                got = at(pixels, x, y)
                if any(abs(e - g) > 1 for e, g in zip(expected, got)):
                    if wrong < report:
                        print(f"  pixel {x},{y}: expected {expected}, got {got}")
                    wrong += 1
                    if limit is not None and wrong >= limit:
                        return wrong
        return wrong

    def axis(size, span, offset, sides):
        if offset:
            return f"moved {offset:+} px by the offset"
        if size % 2 == span % 2:
            return "exactly centered"
        return f"half a pixel {sides[lean]} the true center"

    wrong = mismatches(0, 0, report=5)
    print(
        f"  {width}x{height} screen, {span_x}x{span_y} crosshair at {left},{top}: ",
        end="",
    )
    print("every pixel matches" if wrong == 0 else f"{wrong} pixels differ")
    if wrong == 0:
        if args.background:
            print(
                f"  its middle pixel is screen pixel {left + span_x // 2},{top + span_y // 2}, "
                f"and the screen's middle pixel is {width // 2},{height // 2}: "
                f"horizontally {axis(width, span_x, args.offset_x, ('left of', 'right of'))}, "
                f"vertically {axis(height, span_y, args.offset_y, ('above', 'below'))}"
            )
        sys.exit(0)

    search = range(-MARGIN // 2, MARGIN // 2 + 1)
    found = [
        (dx, dy)
        for dy in search
        for dx in search
        if (dx, dy) != (0, 0) and mismatches(dx, dy, limit=1) == 0
    ]
    if found:
        dx, dy = found[0]
        where = " and ".join(
            f"{abs(d)} px {word}"
            for d, word in (
                (dx, "right" if dx > 0 else "left"),
                (dy, "down" if dy > 0 else "up"),
            )
            if d
        )
        print(
            f"  the crosshair is drawn at {left + dx},{top + dy}, "
            f"{where} from where it should be"
        )
    else:
        print(
            "  the crosshair matches nowhere nearby: is the overlay showing a different "
            "crosshair, or did the screen change between the screenshots?"
        )
    sys.exit(1)


main()
