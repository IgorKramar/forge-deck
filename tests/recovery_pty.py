"""Offline cross-process recovery with the real terminal and a fake GitHub CLI."""
from contextlib import contextmanager
import fcntl
import json
import os
from pathlib import Path
import pty
import re
import select
import struct
import subprocess
import sys
import tempfile
import termios
import time
import unicodedata

F2, F3, F4, F6 = b"\x1bOQ", b"\x1bOR", b"\x1bOS", b"\x1b[17~"
START = "## Проверка\n\nqG? 日本語"
SUFFIX = "Edited-42"

# The test PATH contains no real provider executables, even as a fallback.
GH = r'''#!/usr/bin/python3
import json, sys
from pathlib import Path
root = Path(__file__).parent
assert sys.argv[1:5] == ["api", "--hostname", "forge.example.org", "--method"]
method, endpoint = sys.argv[5], sys.argv[-1]
path, _, query = endpoint.partition("?")
repo = dict(id=134, name="sample-recovery", full_name="example/sample-recovery",
            archived=False, permissions={"pull": not (root / "restricted").exists()}, has_issues=True)
issue = dict(id=724, number=7, state="open", title="Investigate-742",
             user={"login": "creator", "id": 73}, locked=False,
             repository_url="https://forge.example.org/api/v3/repos/example/sample-recovery")
project = "repos/example/sample-recovery"
comments = project + "/issues/7/comments"
actor = int((root / "account").read_text())
posts = root / "posts"
with (root / "calls").open("a") as log:
    print(method, endpoint, file=log)
if method == "POST":
    assert path == comments and "--input" in sys.argv and actor == 42
    payload = json.load(sys.stdin)
    assert payload["body"] not in sys.argv
    # The pending marker must already exist before the CLI has a chance to write.
    record, = (root / "state").rglob("*.json")
    assert '"pending":true' in record.read_text()
    assert "synthetic-only" not in record.read_text()
    with posts.open("a") as log:
        print(json.dumps(payload), file=log)
    # The server accepted the body, but the client never received a receipt.
    print("timeout waiting for response", file=sys.stderr)
    sys.exit(1)
assert method == "GET"
if path == "user/repos":
    result = [repo]
elif path == project:
    result = repo
elif path == "user":
    result = dict(login="reviewer", id=actor)
elif path == project + "/issues":
    result = [issue]
elif path == project + "/issues/7":
    result = dict(issue, body="Details-742")
elif path == comments:
    result = [dict(id=12, user=issue["user"], body="Discussion-742")]
    if (root / "visible").exists() and "per_page=100" in query:
        body = json.loads(posts.read_text())["body"]
        result.append(dict(id=13, user={"login":"reviewer", "id":42}, body=body))
else:
    raise AssertionError(endpoint)
print(json.dumps(result))
'''

EDITOR = r'''#!/usr/bin/python3
import os, sys, termios
from pathlib import Path
assert os.isatty(0) and termios.tcgetattr(0)[3] & termios.ICANON
assert len(sys.argv) == 2 and "GH_TOKEN" not in os.environ
file = Path(sys.argv[1])
assert file.stat().st_mode & 0o777 == 0o600
assert file.parent.stat().st_mode & 0o777 == 0o700
assert "日本語" in file.read_text()
with file.open("a") as f:
    f.write("\nEdited-42")
'''


@contextmanager
def session(binary, root, account=42, crash=False, demo=None, gitlab=False):
    (root / "account").write_text(str(account))
    master, slave = pty.openpty()
    original = termios.tcgetattr(slave)
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 44, 160, 0, 0))

    def setup():
        os.setsid()
        fcntl.ioctl(slave, termios.TIOCSCTTY, 0)

    env = dict(PATH=str(root), HOME=str(root), EDITOR=str(root / "editor"),
               XDG_CONFIG_HOME=str(root / "config"), XDG_STATE_HOME=str(root / "state"),
               TERM="xterm-256color", LANG="C.UTF-8", GH_TOKEN="synthetic-only",
               TMPDIR=str(root), TMP=str(root), TEMP=str(root))
    process = subprocess.Popen(
        [str(binary), "--provider", "gitlab" if gitlab else "github", "--host", "forge.example.org", "--lang", "en"]
        if not demo else [str(binary), "--demo", "--provider", demo[0], "--lang", demo[1]],
        stdin=slave, stdout=slave, stderr=slave, env=env, cwd=root, preexec_fn=setup,
    )
    output = bytearray()
    grid = [[" "] * 160 for _ in range(44)]
    cursor = [0, 0]

    def render(frame):
        # Ratatui redraws only changed cells. Cursor jumps can split words.
        for item in re.split(r"(\x1b\[[0-9;?]*[a-zA-Z])", frame.decode(errors="replace")):
            if item.startswith("\x1b"):
                if item.endswith("H") and ";" in item:
                    cursor[:] = [int(n) - 1 for n in item[2:-1].split(";")]
                elif item == "\x1b[2J":
                    grid[:] = [[" "] * 160 for _ in range(44)]
            else:
                for ch in item:
                    y, x = cursor
                    if 0 <= y < 44 and 0 <= x < 160:
                        grid[y][x] = ch
                    cursor[1] += 2 if unicodedata.east_asian_width(ch) in "WF" else 1
        return "\n".join("".join(row) for row in grid)

    def step(keys, expected):
        before = len(output)
        if keys:
            assert os.write(master, keys) == len(keys)
        end = time.monotonic() + 6
        while time.monotonic() < end:
            if select.select([master], [], [], 0.05)[0]:
                chunk = os.read(master, 65536)
                # Re-entering the alternate screen may query cursor position.
                if b"\x1b[6n" in output[-3:] + chunk:
                    os.write(master, b"\x1b[1;1R")
                output.extend(chunk)
                if output.endswith(b"\x1b[?25l"):
                    text = render(output[before:])
                    before = len(output)
                    if expected in text:
                        return text
            elif process.poll() is not None:
                break
        calls = root / "calls"
        raise AssertionError((expected, calls.read_text()[-500:] if calls.exists() else "",
                              render(output[before:])))

    try:
        if not demo and not gitlab:
            step(b"", "sample-recovery")
            step(b"i", "Investigate-742")
            step(b"\r", "Details-742")
            step(b"c", "Discussion-742")
        yield step
        if crash:
            # Simulate loss of this isolated TUI, with no opportunity for an exit hook.
            assert process.poll() is None
            process.kill()
            process.wait(timeout=4)
            return
        os.write(master, b"\x03")
        assert process.wait(timeout=4) == 0
        assert termios.tcgetattr(slave) == original
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        os.close(master)
        os.close(slave)


def check(binary, root):
    for name, script in [("gh", GH), ("editor", EDITOR)]:
        path = root / name
        path.write_text(script)
        path.chmod(0o700)

    with session(binary, root, crash=True) as step:
        step(b"a", "account #42")
        step(b"\x1b[200~" + START.encode() + b"\x1b[201~", "Проверка")

    with session(binary, root, account=43) as step:
        screen = step(b"a", "account #43")
        assert "Проверка" not in screen
        step(b"\x1b", "Discussion-742")

    with session(binary, root) as step:
        step(b"a", "Проверка")
        (root / "restricted").touch()
        step(F2, "unavailable for this account")
        (root / "restricted").unlink()
        step(F3, SUFFIX)
        step(F2, "Target checked")
        (root / "account").write_text("43")
        step(F4, "unavailable for this account")
        assert not (root / "posts").exists()

    with session(binary, root) as step:
        step(b"a", SUFFIX)
        step(F2, "Target checked")
        step(F4, "outcome unknown")

    with session(binary, root) as step:
        assert "Delivery unknown" in step(b"a", SUFFIX)
        step(F6, "Unconfirmed")
        (root / "visible").touch()
        step(F6, "Match found")
        (root / "visible").unlink()
        step(F2 + F4 + F6, "Unconfirmed")

    assert (root / "calls").read_text().count("POST ") == 1
    assert json.loads((root / "posts").read_text()) == {"body": START + "\n" + SUFFIX}
    assert not list((root / "state").rglob(".edit-*"))
    print("PTY recovery, editor, identity change, lost acknowledgement and reconciliation passed")



GLAB = r'''#!/usr/bin/python3
import json, sys
from pathlib import Path
root = Path(__file__).parent
assert sys.argv[1:5] == ["api", "--hostname", "forge.example.org", "--method"]
method, path = sys.argv[5], sys.argv[-1].split("?")[0]
project = dict(id=29, path_with_namespace="sample/gitlab-pty", name="gitlab-pty", archived=False)
head = ("c" if (root / "push").exists() else "b") * 40
refs = dict(base_sha="1"*40, start_sha="2"*40, head_sha=head)
mr = dict(id=298, iid=8, project_id=29, title="Bounded-retries", description="Review-298",
          sha=head, diff_refs=refs, state="opened", source_branch="fix", target_branch="main")
base = "projects/29/merge_requests/8"
if method == "POST":
    with (root / "lab-posts").open("a") as log:
        print(path, file=log)
    assert path == base + "/discussions" and "--input" in sys.argv
    data = json.load(sys.stdin)
    assert head == "b"*40 and data["body"] == "Discuss-298"
    assert data["position"] == dict(refs, old_path="old.rs", new_path="new.rs",
                                    new_line=12, position_type="text")
    result = dict(id="thread88", notes=[dict(data, id=28, author={"id":42})])
else:
    assert method == "GET"
    result = {"user":dict(id=42, username="reviewer"), "projects":[project], "projects/29":project,
              "merge_requests":[mr], "projects/29/merge_requests":[mr], base:mr,
              base + "/diffs":[dict(old_path="old.rs", new_path="new.rs", renamed_file=True,
                                    diff="@@ -11,0 +12 @@\n+bounded_retry()")]}[path]
print(json.dumps(result))
'''


def changed_head(binary, root):
    tool = root / "glab"
    tool.write_text(GLAB)
    tool.chmod(0o700)
    pushed = root / "push"
    for first in (True, False):
        with session(binary, root, gitlab=True) as step:
            step(b"", "gitlab-pty")
            step(b"m", "Bounded-retries")
            step(b"\r", "HEAD: bbbbb")
            step(b"d", "bounded_retry")
            step(b"jja", "account #42")
            if first:
                step(b"Discuss-298", "Discuss-298")
            step(F2, "Confirm action?")
            if first:
                pushed.touch()
                step(F4, "HEAD changed")
                assert not (root / "lab-posts").exists()
                pushed.unlink()
            else:
                step(F4, "Change applied")
    assert (root / "lab-posts").read_text().splitlines() == ["projects/29/merge_requests/8/discussions"]
    print("GitLab PTY rejected stale HEAD and restored the original inline draft")


def review(binary, root, provider, language):
    ru = language == "ru"
    title = "Уточнить повторы" if ru else "Refine upstream"
    preview = "Просмотр · деморежим" if ru else "Preview · demo only"
    success = "Изменение применено" if ru else "Change applied"
    with session(binary, root, demo=(provider, language)) as step:
        step(b"", "api-gateway")
        step(b"m", title)
        step(b"\r", "HEAD")
        step(b"d", "MAX_RETRIES")
        step(b"vjj|a", "Комментарий к строке" if ru else "Line comment")
        step(b"\x1b[200~## PTY-line-240\nqG?\x1b[201~", "PTY-line-240")
        step(F2, preview)
        step(F4, success)
        step(b"u", "PTY-line-240")
        step(b"a", "Ответ" if ru else "Reply")
        step(b"PTY-reply-241", "PTY-reply-241")
        step(F2, preview)
        step(F4, "PTY-reply-241")
        step(b"\x1b", "MAX_RETRIES")
        step(b"\x1b", title)
        if provider == "github":
            for key, text in [(b"C", b"PTY-opinion"), (b"X", b"PTY-revise")]:
                step(key, "HEAD")
                step(text, text.decode())
                step(F2, preview)
                step(F4, success)
        step(b"A", "Одобрить" if ru else "Approve")
        step(F2, preview)
        step(F4, success)
        step(b"M", "Слияние" if ru else "Merge")
        step(F2, preview)
        step(F4, "merged")
    print("Review PTY", provider, language, "passed")


if __name__ == "__main__":
    executable = Path(sys.argv[1] if len(sys.argv) > 1 else "target/debug/forge-deck").resolve()
    with tempfile.TemporaryDirectory(prefix="forge-recovery-") as directory:
        check(executable, Path(directory))
        changed_head(executable, Path(directory))
        for provider in ("github", "gitlab"):
            for language in ("en", "ru"):
                review(executable, Path(directory), provider, language)
