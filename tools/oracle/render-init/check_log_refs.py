"""Checks the capture references in the Rust comments of the DirectDraw 7 profile.

Every comment of dx7_profile.rs and dx7_launch.rs that names a line of a capture log
(`native.log:N`, `fullscreen-800x600x32/native.log:N`, or a following `:N` of the same
comment) must name a line that carries the marker written after it in backticks. A line
reference followed by several markers ("`a`, `b`") checks the first on line N and each
further one on one of the next lines. A marker matches a log line when each of its words
starts a word of that line, in order (`==SVC niGetD3DVideoModeList list` matches
`==SVC niGetD3DVideoModeList(0)=20 list=03061070`); placeholder words `n` and `k` match any
word.

    python tools/oracle/render-init/check_log_refs.py [batch folder]

The batch folder defaults to target/oracle/render-init-batch-20261213-103958. Prints every
reference with its verdict and exits with 1 when one does not match or has no marker.
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[3]
FILES = [
    ROOT / "adapters/fparkan-render-vulkan/src/ffi/dx7_profile.rs",
    ROOT / "adapters/fparkan-render-vulkan/src/ffi/dx7_launch.rs",
]
DEFAULT_RUN = "windowed-800x600x32"
# How far after the referenced line a second or third marker of the same reference may be.
FOLLOWING = 12

TOKEN = re.compile(
    r"(?P<run>[a-z0-9-]+/)?native\.log:(?P<line>\d+)"
    r"|(?<![\w.])(?P<colon>:)(?P<cline>\d{3,5})\b"
    r"|`(?P<marker>[^`]+)`"
)


def comment_blocks(text):
    """Consecutive comment lines joined, with the source line of the block start."""
    block, start = [], None
    for number, line in enumerate(text.splitlines(), 1):
        stripped = line.strip()
        if stripped.startswith("//"):
            if start is None:
                start = number
            block.append(stripped.lstrip("/!").strip())
        else:
            if block:
                yield start, " ".join(block)
            block, start = [], None
    if block:
        yield start, " ".join(block)


def matches(marker, line):
    words = line.split()
    at = 0
    for want in marker.split():
        while at < len(words) and not (want in ("n", "k") or words[at].startswith(want)):
            at += 1
        if at == len(words):
            return False
        at += 1
    return True


def main():
    batch = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else (
        ROOT / "target/oracle/render-init-batch-20261213-103958"
    )
    logs = {}

    def log(run):
        if run not in logs:
            path = batch / run / "native.log"
            logs[run] = path.read_text(encoding="latin-1").split("\n")
        return logs[run]

    failures = 0
    checked = 0
    for path in FILES:
        text = path.read_text(encoding="utf-8")
        for start, block in comment_blocks(text):
            run = DEFAULT_RUN
            pending = []  # (run, line) waiting for their marker
            last = None  # (references, markers seen) of the last references with a marker
            refs = []
            end = 0
            for token in TOKEN.finditer(block):
                # A further marker belongs to the last reference only when it follows the
                # previous marker directly (", `b`"); other text ends the reference.
                if last is not None and not re.fullmatch(r"\s*,\s*(and\s+)?", block[end : token.start()]):
                    last = None
                end = token.end()
                if token.group("line") or token.group("cline"):
                    if token.group("line"):
                        run = (token.group("run") or DEFAULT_RUN + "/").rstrip("/")
                        number = int(token.group("line"))
                    else:
                        number = int(token.group("cline"))
                    pending.append((run, number))
                    last = None
                elif token.group("marker"):
                    marker = token.group("marker")
                    if pending:
                        for ref in pending:
                            refs.append((ref, marker, 0))
                        last = (pending, 1)
                        pending = []
                    elif last is not None:
                        group, extra = last
                        for ref in group:
                            refs.append((ref, marker, extra))
                        last = (group, extra + 1)
            for ref in pending:
                refs.append((ref, None, 0))
            for (run, number), marker, extra in refs:
                checked += 1
                where = f"{path.name}:{start} {run}/native.log:{number}"
                if marker is None:
                    failures += 1
                    print(f"NO MARKER {where}: {log(run)[number - 1].strip()[:90]}")
                    continue
                lines = log(run)
                window = [number] if extra == 0 else range(number + 1, number + FOLLOWING + 1)
                if any(0 < n <= len(lines) and matches(marker, lines[n - 1]) for n in window):
                    print(f"ok        {where} `{marker}`")
                else:
                    failures += 1
                    print(
                        f"MISMATCH  {where} `{marker}`: line is "
                        f"{lines[number - 1].strip()[:90]!r}"
                    )
    print(f"{checked} references, {failures} failures")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
