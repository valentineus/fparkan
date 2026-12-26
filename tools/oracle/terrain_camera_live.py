"""Convert a paired CDB terrain camera capture to a TSV.

Usage: python tools/oracle/terrain_camera_live.py window-native.log --output camera.tsv
"""

import argparse
import csv
from pathlib import Path
import re


FIELDS = (
    "kind seq write_seq prior_writes epoch control_return_rva tid receiver parent "
    "mode joint dirty_before dirty_after guard_before guard_after eax "
    "parent_of_parent parent_joint parent_cache parent_matrix_ptr local_ptr "
    "request local_before local_after world_before world_after parent_matrix "
    "resolved_local resolved_world"
).split()

HEX = r"[0-9a-fA-F]"
WORD = rf"{HEX}{{8}}"
BYTE = rf"{HEX}{{2}}"
TID = rf"{HEX}{{1,8}}"
DECIMAL = r"[0-9]+"
DUMP = re.compile(rf"^({WORD})  +({WORD}) +({WORD}) +({WORD}) +({WORD})\s*$")
RETURN_RVAS = {0x100: 0x23899, 0x200: 0x2387C}


class Capture:
    def __init__(self, path):
        self.path = path
        self.lines = path.read_text(encoding="utf-8-sig").splitlines()
        self.i = 0

    def fail(self, context, message):
        raise ValueError(f"{self.path}:{self.i + 1}: {context}: {message}")

    def line(self):
        if self.i >= len(self.lines):
            self.fail("capture", "unexpected end of file")
        return self.lines[self.i]

    def header(self, tag, fields, context):
        pattern = re.escape(tag) + "".join(
            rf" {name}=({pattern})" for name, pattern in fields
        )
        match = re.fullmatch(pattern, self.line())
        if not match:
            self.fail(context, f"expected {tag}, got {self.line()!r}")
        self.i += 1
        return {name: int(value, 10 if pattern == DECIMAL else 16)
                for (name, pattern), value in zip(fields, match.groups())}

    def matrix(self, tag, context, address=None):
        if self.line() != tag:
            self.fail(context, f"expected {tag}, got {self.line()!r}")
        self.i += 1
        words = []
        start = address
        for _ in range(4):
            match = DUMP.fullmatch(self.line())
            if not match:
                self.fail(context, f"invalid {tag} dump row {self.line()!r}")
            at = int(match[1], 16)
            if start is None:
                start = at
            if not start or start & 3 or start > 0xFFFFFFFF - 63:
                self.fail(context, f"invalid {tag} matrix address {start:08x}")
            if at != start + 4 * len(words):
                self.fail(context, f"{tag} address {at:08x}, expected {start + 4 * len(words):08x}")
            words.extend(word.lower() for word in match.groups()[1:])
            self.i += 1
        return ",".join(words)


def word(value):
    return f"{value:08x}"


def byte(value):
    return f"{value:02x}"


def new_row(kind, seq, write_seq, epoch, tid, receiver, parent):
    row = dict.fromkeys(FIELDS, "")
    row.update(kind=kind, seq=seq, write_seq=write_seq, epoch=epoch,
               tid=word(tid), receiver=word(receiver), parent=word(parent))
    return row


def parse(path):
    source = Capture(path)
    rows = []
    last_write = {}
    epoch = -1
    epoch_writes = 0
    base = None
    writes = 0
    composes = 0
    complete = False

    while source.i < len(source.lines):
        line = source.line()
        if line.startswith("CAM_CONTROL_REARM"):
            if complete:
                source.fail("rearm", "after completion")
            base = source.header("CAM_CONTROL_REARM", [("base", WORD)], "rearm")["base"]
            if not base:
                source.fail("rearm", "null Control base")
            epoch += 1
            epoch_writes = 0
        elif line.startswith("CAM_TERRAIN_IN "):
            context = f"write {writes}"
            if complete or base is None:
                source.fail(context, "write after completion or before Control rearm")
            start = source.header("CAM_TERRAIN_IN", [
                ("tid", TID), ("receiver", WORD), ("ret", WORD), ("parent", WORD),
                ("joint", WORD), ("dirty", WORD), ("guard", BYTE),
            ], context)
            receiver = start["receiver"]
            if not receiver:
                source.fail(context, "null receiver")
            rva = start["ret"] - base
            if rva not in RETURN_RVAS.values():
                source.fail(context, f"return {start['ret']:08x} outside the two Control exits")
            request = source.matrix("CAM_REQUEST", context)
            local_before = source.matrix("CAM_LOCAL_BEFORE", context, receiver + 0x1C)
            world_before = source.matrix("CAM_WORLD_BEFORE", context, receiver + 0x5C)
            end = source.header("CAM_TERRAIN_OUT", [
                ("mode", rf"{HEX}{{3}}"), ("tid", TID), ("receiver", WORD),
                ("eax", WORD), ("dirty", WORD), ("guard", BYTE),
            ], context)
            if (end["tid"], end["receiver"]) != (start["tid"], receiver):
                source.fail(context, "IN/OUT tid or receiver mismatch")
            if RETURN_RVAS.get(end["mode"]) != rva:
                source.fail(context, f"mode {end['mode']:x} does not match return RVA {rva:x}")
            local_after = source.matrix("CAM_LOCAL_AFTER", context, receiver + 0x1C)
            world_after = source.matrix("CAM_WORLD_AFTER", context, receiver + 0x5C)
            row = new_row("write", writes, writes, epoch, start["tid"], receiver, start["parent"])
            row.update(control_return_rva=word(rva), mode=word(end["mode"]), joint=word(start["joint"]),
                       dirty_before=word(start["dirty"]), dirty_after=word(end["dirty"]),
                       guard_before=byte(start["guard"]), guard_after=byte(end["guard"]), eax=word(end["eax"]),
                       request=request, local_before=local_before, local_after=local_after,
                       world_before=world_before, world_after=world_after)
            rows.append(row)
            last_write[(epoch, start["tid"], receiver)] = row
            writes += 1
            epoch_writes += 1
        elif line.startswith("CAM_TERRAIN_PARENT "):
            context = f"compose {composes}"
            if complete or base is None:
                source.fail(context, "compose after completion or before Control rearm")
            parent = source.header("CAM_TERRAIN_PARENT", [
                ("seq", DECIMAL), ("tid", TID), ("receiver", WORD), ("parent", WORD),
                ("parent_matrix", WORD), ("local_matrix", WORD), ("prior_writes", DECIMAL),
            ], context)
            if parent["seq"] != composes:
                source.fail(context, f"raw sequence {parent['seq']} is out of order")
            if parent["prior_writes"] != epoch_writes:
                source.fail(context, f"prior_writes {parent['prior_writes']} != completed writes in epoch {epoch_writes}")
            if not parent["parent"] or parent["parent_matrix"] != parent["parent"] + 0x778:
                source.fail(context, "parent_matrix is not parent + 0x778")
            if not parent["receiver"] or parent["local_matrix"] != parent["receiver"] + 0x1C:
                source.fail(context, "local_matrix is not receiver + 0x1c")
            key = (epoch, parent["tid"], parent["receiver"])
            previous = last_write.get(key)
            if previous is None:
                source.fail(context, "no completed write for this epoch, tid and receiver")
            if previous["parent"] != word(parent["parent"]):
                source.fail(context, "parent differs from the associated write")
            parent_matrix = source.matrix("CAM_PARENT_WORDS", context, parent["parent_matrix"])
            local = source.matrix("CAM_RESOLVED_LOCAL", context, parent["local_matrix"])
            world = source.matrix("CAM_RESOLVED_WORLD", context, parent["receiver"] + 0x5C)
            cache = source.header("CAM_PARENT_CACHE", [
                ("parent_of_parent", WORD), ("joint", WORD), ("cache", BYTE),
            ], context)
            if local != previous["local_after"]:
                source.fail(context, "resolved_local differs from the associated write's local_after")
            row = new_row("compose", composes, previous["write_seq"], epoch, parent["tid"],
                          parent["receiver"], parent["parent"])
            row.update(prior_writes=parent["prior_writes"], parent_of_parent=word(cache["parent_of_parent"]),
                       parent_joint=word(cache["joint"]), parent_cache=byte(cache["cache"]),
                       parent_matrix_ptr=word(parent["parent_matrix"]), local_ptr=word(parent["local_matrix"]),
                       parent_matrix=parent_matrix, resolved_local=local, resolved_world=world)
            rows.append(row)
            composes += 1
        elif line == "CAM_TERRAIN_PARENT_DONE":
            if complete or not writes or not composes:
                source.fail("completion", "duplicate or empty capture")
            complete = True
            source.i += 1
        elif line.startswith(("CAM_TERRAIN_", "CAM_REQUEST", "CAM_LOCAL_", "CAM_WORLD_",
                              "CAM_PARENT_", "CAM_RESOLVED_")):
            source.fail("capture", f"unexpected marker {line!r}")
        else:
            source.i += 1

    if not complete:
        source.fail("capture", "missing CAM_TERRAIN_PARENT_DONE")
    return rows, writes, composes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    try:
        if args.trace.resolve() == args.output.resolve():
            raise ValueError("input and output paths must differ")
        rows, writes, composes = parse(args.trace)
        with args.output.open("w", encoding="ascii", newline="") as stream:
            writer = csv.DictWriter(stream, FIELDS, delimiter="\t", lineterminator="\n")
            writer.writeheader()
            writer.writerows(rows)
    except (OSError, UnicodeError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    changed = sum(row["kind"] == "write" and row["local_before"] != row["local_after"] for row in rows)
    print(f"{writes} writes ({changed} changed), {composes} composes, saved {args.output}")


if __name__ == "__main__":
    main()
