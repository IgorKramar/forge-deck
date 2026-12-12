"""Record real Forge Deck PTY output and render terminal cells. Optional pyte + Pillow."""
import codecs
import fcntl
import json
import os
import pty
import select
import struct
import subprocess
import sys
import tempfile
import termios
import time
from pathlib import Path

import pyte
from PIL import Image, ImageDraw, ImageFont

FONT = os.environ.get("DECK_FONT", "JetBrainsMonoNerdFont-Regular.ttf")
ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs" / "screenshots" / "tour"


def screenshot(screen, name):
    font = ImageFont.truetype(FONT, 15)
    bold = ImageFont.truetype(FONT.replace("Regular", "Bold"), 15)
    w, h = 9, 19
    image = Image.new("RGB", (screen.columns * w, screen.lines * h))
    draw = ImageDraw.Draw(image)
    for y in range(screen.lines):
        for x in range(screen.columns):
            cell = screen.buffer[y][x]
            fg = "#" + cell.fg if len(cell.fg) == 6 else "#c0caf5"
            bg = "#" + cell.bg if len(cell.bg) == 6 else "#1a1b26"
            if cell.reverse:
                fg, bg = bg, fg
            draw.rectangle((x*w, y*h, (x+1)*w-1, (y+1)*h-1), fill=bg)
            draw.text((x*w, y*h+15), cell.data, anchor="ls", fill=fg, font=bold if cell.bold else font)
    image.save(OUT / (name + ".png"))


def capture(binary, columns, rows, steps, language="en", provider="github", record=False):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, columns, 0, 0))
    screen = pyte.Screen(columns, rows)
    stream = pyte.Stream(screen)
    decode = codecs.getincrementaldecoder("utf-8")()
    events = [dict(version=2, width=columns, height=rows, title="Forge Deck · Offline tour",
                   env={"TERM": "xterm-256color"})]
    start = time.monotonic()

    def drain(seconds):
        until = time.monotonic() + seconds
        while (remaining := until - time.monotonic()) > 0 and select.select([master], [], [], remaining)[0]:
            data = decode.decode(os.read(master, 65536))
            stream.feed(data)
            events.append([round(time.monotonic()-start, 4), "o", data])

    with tempfile.TemporaryDirectory() as home:
        cmd = [binary, "--demo", "--lang", language, "--provider", provider]
        with subprocess.Popen(cmd, stdin=slave, stdout=slave, stderr=slave,
                              env={"HOME":home, "TERM":"xterm-256color"}) as proc:
            try:
                drain(0.3)
                for keys, name, expected in steps:
                    for key in keys:
                        os.write(master, key.encode())
                        drain(0.25 if record else 0.1)
                    if record:
                        drain(1.3)
                    text = "\n".join(screen.display)
                    assert expected in text and proc.poll() is None, (name, text)
                    if name:
                        screenshot(screen, name)
                os.write(master, b"\x03")
                drain(0.25)
                assert proc.wait(2) == 0
            finally:
                if proc.poll() is None:
                    proc.kill()
                os.close(master)
                os.close(slave)
    if record:
        (OUT / "demo.cast").write_text("".join(json.dumps(e, ensure_ascii=False)+"\n" for e in events))


if __name__ == "__main__":
    OUT.mkdir(exist_ok=True, parents=True)
    exe = str(Path(sys.argv[1]).resolve())
    capture(exe, 124, 32, [
        ("", "repositories", "api-gateway"), ("m\r", "review", "Refine upstream retries"),
        ("d", "diff", "src/main.rs"), ("v", "split", "src/main.rs"),
        ("u", "inline", "per peer"), ("i", "issues", "latency"), ("\r", "issue", "histogram"),
        ("p", "actions", "CI"), ("\r\r", "log", "job log"),
        ("5", "inbox", "review_requested"), ("w", "workspace", "Workspace"),
        ("\x1b1T", "daylight", "api-gateway")
    ], record=True)
    capture(exe, 80, 24, [("4", "compact", "задачи")], "ru", "gitlab")
    capture(exe, 156, 38, [("p", "pipelines", "main"), ("t", "releases", "v2.1")], "en", "gitlab")
