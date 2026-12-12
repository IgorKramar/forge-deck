"""Reproduce the 0.5 review images from real offline sessions."""
import sys
from pathlib import Path
from capture import capture, OUT

if __name__ == "__main__":
    OUT.mkdir(exist_ok=True, parents=True)
    exe = str(Path(sys.argv[1]).resolve())
    preview, submit = "\x1bOQ", "\x1bOS"
    message = "\x1b[200~## Retry budget\n\nCan we cover the exact timeout boundary in a test?\n\n- elapsed = 2,999 ms\n- elapsed = 3,000 ms\x1b[201~"
    capture(exe, 114, 28, [
        ("m\rdvjj|", "cursor", "MAX_RETRIES"),
        (["a", message, preview], "line-preview", "Preview · demo only"),
        ([submit, "u"], "conversation", "Retry budget"),
    ])
    capture(exe, 104, 26, [
        ("m\rM", None, "HEAD"),
        ([preview], "merge-preview", "Просмотр · деморежим"),
        (["\x1b", "\x1b"], None, "HEAD"),
    ], "ru", "gitlab")
