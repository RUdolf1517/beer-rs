#!/usr/bin/env python3
"""Capture a live beer-rs frame from a PTY and write an SVG screenshot.

Usage:
    cargo build --release --locked
    python3 scripts/screenshot.py

The script only understands the small subset of ANSI used by beer-rs
(absolute cursor positioning, truecolor SGR, erase and alternate screen).
"""

import argparse
import codecs
import fcntl
import os
import pty
import re
import select
import struct
import subprocess
import sys
import termios
import time
from xml.sax.saxutils import escape

ANSI_RE = re.compile(r"\x1b\[([0-9;?<>]*)([@-~])")


def xterm_color(index):
    base = [
        "#000000", "#800000", "#008000", "#808000",
        "#000080", "#800080", "#008080", "#c0c0c0",
        "#808080", "#ff0000", "#00ff00", "#ffff00",
        "#0000ff", "#ff00ff", "#00ffff", "#ffffff",
    ]
    if index < 16:
        return base[index]
    if index < 232:
        index -= 16
        levels = (0, 95, 135, 175, 215, 255)
        return "#{:02x}{:02x}{:02x}".format(
            levels[index // 36], levels[(index // 6) % 6], levels[index % 6]
        )
    gray = 8 + (index - 232) * 10
    return "#{:02x}{:02x}{:02x}".format(gray, gray, gray)


class Screen:
    def __init__(self, width, height):
        self.width = width
        self.height = height
        self.cells = [[(" ", None, None) for _ in range(width)] for _ in range(height)]
        self.x = 0
        self.y = 0
        self.fg = None
        self.bg = None
        self.pending = ""

    def clear(self):
        self.cells = [[(" ", None, None) for _ in range(self.width)] for _ in range(self.height)]

    def put(self, character):
        if self.x >= self.width:
            self.x = 0
            self.y += 1
        if 0 <= self.x < self.width and 0 <= self.y < self.height:
            self.cells[self.y][self.x] = (character, self.fg, self.bg)
        self.x += 1

    def feed(self, text):
        text = self.pending + text
        self.pending = ""
        index = 0
        while index < len(text):
            character = text[index]
            if character == "\x1b":
                next_index = self.escape(text, index)
                if next_index is None:
                    self.pending = text[index:]
                    return
                index = next_index
                continue
            if character == "\r":
                self.x = 0
            elif character == "\n":
                self.y += 1
            elif character == "\b":
                self.x = max(0, self.x - 1)
            elif character == "\x07" or ord(character) < 32:
                pass
            else:
                self.put(character)
            index += 1

    def escape(self, text, index):
        if index + 1 >= len(text):
            return None
        kind = text[index + 1]
        if kind == "[":
            match = ANSI_RE.match(text, index)
            if match is None:
                return None
            self.csi(match.group(1), match.group(2))
            return match.end()
        if kind == "]":
            end = index + 2
            while end < len(text):
                if text[end] == "\x07":
                    return end + 1
                if text[end] == "\x1b" and end + 1 < len(text) and text[end + 1] == "\\":
                    return end + 2
                end += 1
            return None
        return min(index + 2, len(text))

    def csi(self, parameters, final):
        private = parameters[:1] in "?><"
        cleaned = parameters[1:] if private else parameters
        values = [int(value) if value.isdigit() else 0 for value in cleaned.split(";")] if cleaned else [0]

        if final in "Hf":
            row = values[0] if values and values[0] else 1
            column = values[1] if len(values) > 1 and values[1] else 1
            self.y = max(0, row - 1)
            self.x = max(0, column - 1)
        elif final == "J":
            if values[0] == 2:
                self.clear()
            elif values[0] == 0:
                for column in range(self.x, self.width):
                    if 0 <= self.y < self.height:
                        self.cells[self.y][column] = (" ", None, None)
                for row in range(self.y + 1, self.height):
                    self.cells[row] = [(" ", None, None) for _ in range(self.width)]
        elif final == "K":
            for column in range(self.x, self.width):
                if 0 <= self.y < self.height:
                    self.cells[self.y][column] = (" ", None, None)
        elif final == "A":
            self.y = max(0, self.y - (values[0] or 1))
        elif final == "B":
            self.y = min(self.height - 1, self.y + (values[0] or 1))
        elif final == "C":
            self.x = min(self.width - 1, self.x + (values[0] or 1))
        elif final == "D":
            self.x = max(0, self.x - (values[0] or 1))
        elif final == "G":
            self.x = max(0, (values[0] or 1) - 1)
        elif final == "d":
            self.y = max(0, (values[0] or 1) - 1)
        elif final == "m":
            self.sgr(cleaned)
        elif final == "h" and private and 1049 in values:
            self.clear()

    def sgr(self, parameters):
        parts = parameters.split(";") if parameters else ["0"]
        index = 0
        while index < len(parts):
            part = parts[index]
            if part == "":
                index += 1
                continue
            try:
                code = int(part)
            except ValueError:
                index += 1
                continue
            if code == 0:
                self.fg = self.bg = None
            elif code == 39:
                self.fg = None
            elif code == 49:
                self.bg = None
            elif code in (38, 48):
                color = None
                if index + 1 < len(parts) and parts[index + 1] == "2" and index + 4 < len(parts):
                    try:
                        color = "#{:02x}{:02x}{:02x}".format(
                            int(parts[index + 2]), int(parts[index + 3]), int(parts[index + 4])
                        )
                    except ValueError:
                        color = None
                    index += 4
                elif index + 1 < len(parts) and parts[index + 1] == "5" and index + 2 < len(parts):
                    try:
                        color = xterm_color(int(parts[index + 2]))
                    except ValueError:
                        color = None
                    index += 2
                if code == 38:
                    self.fg = color
                else:
                    self.bg = color
            index += 1


def capture(binary, width, height, delay, keys):
    master, slave = pty.openpty()
    try:
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))
        environment = os.environ.copy()
        environment.setdefault("TERM", "xterm-256color")
        process = subprocess.Popen(
            [binary],
            stdin=slave,
            stdout=slave,
            stderr=subprocess.DEVNULL,
            env=environment,
        )
    finally:
        os.close(slave)

    screen = Screen(width, height)
    decoder = codecs.getincrementaldecoder("utf-8")("replace")
    rendered_at = None
    deadline = time.monotonic() + 8
    try:
        while time.monotonic() < deadline:
            ready, _, _ = select.select([master], [], [], 0.05)
            if ready:
                try:
                    data = os.read(master, 65536)
                except OSError:
                    break
                if not data:
                    break
                screen.feed(decoder.decode(data))
                if rendered_at is None and any(
                    cell[2] is not None for row in screen.cells for cell in row
                ):
                    rendered_at = time.monotonic()
                    if keys:
                        os.write(master, keys.encode())
            if rendered_at is not None and time.monotonic() - rendered_at >= delay:
                break

        if rendered_at is None:
            raise RuntimeError("beer-rs did not render a frame")

        snapshot = [row[:] for row in screen.cells]
        try:
            os.write(master, b"q")
        except OSError:
            pass
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
        return snapshot
    finally:
        os.close(master)


def write_svg(cells, width, height, scale, output):
    cell_width = 8
    cell_height = 16
    default_bg = "#0b0e10"
    default_fg = "#c8d0d2"
    font = "Menlo, Consolas, 'DejaVu Sans Mono', monospace"

    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" role="img" '
        f'aria-label="beer-rs running in an 80x24 terminal" '
        f'width="{width * cell_width * scale}" height="{height * cell_height * scale}" '
        f'viewBox="0 0 {width * cell_width} {height * cell_height}" '
        f'shape-rendering="crispEdges">',
        f'<rect width="100%" height="100%" fill="{default_bg}"/>',
    ]

    for y, row in enumerate(cells):
        x = 0
        while x < width:
            background = row[x][2]
            if background is None:
                x += 1
                continue
            end = x + 1
            while end < width and row[end][2] == background:
                end += 1
            parts.append(
                f'<rect x="{x * cell_width}" y="{y * cell_height}" '
                f'width="{(end - x) * cell_width}" height="{cell_height}" fill="{background}"/>'
            )
            x = end

    for y, row in enumerate(cells):
        for x, (character, foreground, _background) in enumerate(row):
            if character == " ":
                continue
            color = foreground or default_fg
            parts.append(
                f'<text x="{x * cell_width}" y="{y * cell_height + 12.5}" '
                f'fill="{color}" font-family="{font}" font-size="14" '
                f'textLength="{cell_width}" lengthAdjust="spacingAndGlyphs">'
                f'{escape(character)}</text>'
            )

    parts.append("</svg>")
    os.makedirs(os.path.dirname(output) or ".", exist_ok=True)
    with open(output, "w", encoding="utf-8") as handle:
        handle.write("\n".join(parts) + "\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/beer")
    parser.add_argument("--output", default="docs/screenshot.svg")
    parser.add_argument("--width", type=int, default=80)
    parser.add_argument("--height", type=int, default=24)
    parser.add_argument("--delay", type=float, default=1.2)
    parser.add_argument("--keys", default="", help="keys to send after the first frame")
    parser.add_argument("--scale", type=int, default=2)
    arguments = parser.parse_args()

    if not os.path.exists(arguments.binary):
        parser.error(f"{arguments.binary} does not exist; run `cargo build --release --locked` first")

    cells = capture(
        arguments.binary,
        arguments.width,
        arguments.height,
        arguments.delay,
        arguments.keys,
    )
    write_svg(cells, arguments.width, arguments.height, arguments.scale, arguments.output)
    print(f"Wrote {arguments.output}", file=sys.stderr)


if __name__ == "__main__":
    main()
