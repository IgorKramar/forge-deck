"""Measure demo startup with a warm filesystem and latency to the first data row."""
import fcntl, os, pty, select, statistics, struct, subprocess, sys, tempfile, termios, time, resource
from pathlib import Path

def measure(binary):
    with tempfile.TemporaryDirectory() as home:
        env = dict(HOME=home, XDG_CONFIG_HOME=home, TERM="xterm-256color")
        cmd = [binary, "--demo", "--provider", "github", "--lang", "en"]
        def elapsed(start):
            return (time.perf_counter() - start) * 1000
        checks, frames = [], []
        for _ in range(15):
            start = time.perf_counter()
            subprocess.run(cmd + ["--check"], check=True, stdout=subprocess.DEVNULL, env=env)
            checks.append(elapsed(start))
            master, slave = pty.openpty()
            fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))
            start = time.perf_counter()
            with subprocess.Popen(cmd, stdin=slave, stdout=slave, stderr=slave, env=env) as proc:
                try:
                    output = bytearray()
                    while b'demo/' not in output:
                        if elapsed(start) > 3000 or not select.select([master], [], [], 3)[0]:
                            raise RuntimeError(output[-200:])
                        output.extend(os.read(master, 65536))
                    frames.append(elapsed(start))
                    os.write(master, b'q')
                    proc.wait(2)
                    assert proc.returncode == 0
                finally:
                    if proc.poll() is None:
                        proc.kill()
                    os.close(slave)
                    os.close(master)
        for label, series in [('check',checks), ('first data',frames)]:
            print(label, 'ms median/min/max', *[round(f(series), 2) for f in (statistics.median, min, max)])
        print('peak child RSS (KiB)',resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)
if __name__ == '__main__':
    measure(str(Path(sys.argv[1]).resolve()))
