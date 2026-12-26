"""Validate and extract matched beginning, composition, mesh copy and return records.

Usage: python -B tools/oracle/animesh_scene_setter_live.py window-native.log scene-setter-live.tsv --check-corrupt-copy
"""

import argparse
import csv
from pathlib import Path, PureWindowsPath
import re


WORD = r"[0-9a-fA-F]{8}"
ROW = re.compile(rf"^({WORD})  +({WORD}(?: +{WORD})*)\s*$")
LOAD = re.compile(rf"^ModLoad: ({WORD}) ({WORD})\s+(.+?\.dll)\s*$", re.IGNORECASE)
UNLOAD = re.compile(rf"^Unload module (.+?\.dll) at ({WORD})\s*$", re.IGNORECASE)
SLOTS = "parent joint provider iface children child_count listeners cw sw tw mxcsr " \
        "request local relative world ready mesh_world mesh_flags child_ids"
FIELDS = (
    "seq control animesh owner scene mesh input "
    + " ".join(f"{name}_before" for name in SLOTS.split())
    + " compose_parent compose_joint parent_matrix inverse dest compose_world fast_rva "
      "compose_cw compose_sw compose_tw compose_mxcsr parent_words inverse_words world_at_compose "
      "event sender origin broker_rva world_at_copy mesh_at_copy mesh_flags_at_copy copies "
    + " ".join(f"{name}_after" for name in SLOTS.split())
).split()


def parse(path, input_lines):
    lines = list(input_lines)
    i = 0
    rows = []
    modules = {}
    observed_base = {}
    bound = None
    pending = None
    complete = False

    def require(test, failure):
        if not test:
            raise ValueError(f"{path}:{i + 1}: {failure}")

    def header(tag, names):
        nonlocal i
        decimal = {"seq", "frames", "phase", "copies", "ordinal", "event"}
        special = {name: r"[0-9]+" for name in decimal}
        special.update({name: r"[0-9a-fA-F]{4}" for name in ("cw", "sw", "tw")})
        special.update({"tid": r"[0-9a-fA-F]{1,8}", "listeners": rf"{WORD},{WORD},{WORD}"})
        if tag == "SETTER_CHILD":
            special["phase"] = "(?:begin|end)"
        names = names.split()
        pattern = tag + "".join(rf" {name}=({special.get(name, WORD)})" for name in names)
        match = re.fullmatch(pattern + r"(?: +(.*))?", lines[i])
        require(match is not None, f"bad {tag} header")
        extras = match.groups()[-1]
        if extras and ROW.fullmatch(extras):
            lines[i] = extras
        else:
            require(not extras or extras.startswith(("***", "quit:")), f"unknown suffix in {tag}")
            i += 1
        return {name: value.lower() if name == "listeners" or (name == "phase" and tag == "SETTER_CHILD")
                else int(value, 10 if name in decimal else 16)
                for name, value in zip(names, match.groups()[:-1])}

    def dump(address, count):
        nonlocal i
        while i < len(lines) and (lines[i].startswith(("start ", "***"))
                                  or re.match(rf"^{WORD} {WORD} +[A-Za-z_]", lines[i])):
            i += 1
        words = []
        while len(words) < count:
            require(i < len(lines), "truncated DWORD dump")
            match = ROW.fullmatch(lines[i])
            require(match is not None, f"bad data row {lines[i]!r}")
            require(int(match[1], 16) == address + 4 * len(words), "wrong DWORD dump address")
            part = match[2].lower().split()
            require(len(part) == min(4, count - len(words)), "wrong DWORD dump length")
            words.extend(part)
            i += 1
        return ",".join(words)

    def snapshot(fields, phase):
        owner, scene, mesh = (fields[key] for key in ("owner", "scene", "mesh"))
        for name, base, offset, words in [
            ("request", owner, 0x2e4, 16), ("local", scene, 0x6f8, 16),
            ("relative", scene, 0x738, 16), ("world", scene, 0x778, 16),
            ("ready", scene, 0x7b8, 1), ("mesh_world", mesh, 0x164, 16),
            ("mesh_flags", mesh, 0x1fc, 1),
        ]:
            fields[name] = dump(base + offset, words)
        count = fields["child_count"]
        if count & 0x80000000:
            count = 0
        require(count <= 32, f"cannot replay bounded child list of {count} entries")
        children = []
        for ordinal in range(count):
            require(i < len(lines), "truncated child list")
            child = header("SETTER_CHILD", "seq phase ordinal id")
            require(child["seq"] == fields["seq"] and child["phase"] == phase
                    and child["ordinal"] == ordinal, "child list pairing mismatch")
            children.append(f"{child['id']:08x}")
        fields["child_ids"] = ",".join(children)

    def identity(fields, expected, names):
        require(all(fields[key] == expected[key] for key in names.split()), "setter pairing mismatch")

    identities = "owner scene mesh"
    state = "parent joint provider iface children child_count listeners cw sw tw mxcsr"
    while i < len(lines):
        line = lines[i]
        if match := LOAD.fullmatch(line):
            key = PureWindowsPath(match[3]).name.lower(), int(match[1], 16)
            modules[key] = int(match[2], 16)
            i += 1
        elif match := UNLOAD.fullmatch(line):
            modules.pop((PureWindowsPath(match[1]).name.lower(), int(match[2], 16)), None)
            i += 1
        elif line.startswith(("SETTER_CONTROL ", "SETTER_ANIMESH ")):
            tag = line.split()[0]
            name = "control" if tag == "SETTER_CONTROL" else "animesh"
            base = header(tag, "base")["base"]
            require((name + ".dll", base) in modules, "rearm disagrees with ModLoad")
            require(pending is None, "image rearmed within a packet")
            observed_base[name] = base
            bound = None
        elif line.startswith("SETTER_BIND "):
            require(pending is None and not complete, "unexpected owner binding")
            bound = header("SETTER_BIND", f"animesh {identities} tid")
            require(bound["animesh"] == observed_base.get("animesh"), "binding disagrees with ModLoad")
        elif line.startswith("SETTER_BEGIN "):
            require(pending is None and bound is not None and not complete, "unexpected entry")
            first = header("SETTER_BEGIN", f"seq {identities} input {state}")
            identity(first, bound, identities)
            require(first["seq"] == len(rows) and first["input"] == first["owner"] + 0x2e4,
                    "wrong entry sequence or input address")
            snapshot(first, "begin")
            pending = {key: first[key] for key in (*identities.split(), "seq", "input")}
            pending.update(observed_base)
            pending.update({f"{name}_before": first[name] for name in SLOTS.split()})
        elif line.startswith("SETTER_COMPOSE "):
            require(pending is not None and "fast_rva" not in pending, "unexpected composition")
            part = header("SETTER_COMPOSE", "seq scene parent joint parent_matrix inverse dest world fast cw sw tw mxcsr")
            identity(part, pending, "seq scene")
            require(part["dest"] == part["scene"] + 0x6f8 and part["world"] == part["scene"] + 0x778,
                    "wrong matrix slots at composition")
            require(part["joint"] == 0xffffffff, "wrong attachment branch at composition")
            fast = [(base, end) for (name, base), end in modules.items()
                    if name == "ngi32.dll" and base <= part["fast"] < end]
            require(len(fast) == 1 and part["fast"] - fast[0][0] == 0x1d9a0, "unexpected FastProc dispatch")
            for name in ("parent", "joint", "world", "cw", "sw", "tw", "mxcsr"):
                pending[f"compose_{name}"] = part[name]
            for name in ("parent_matrix", "inverse", "dest"):
                pending[name] = part[name]
            pending["fast_rva"] = 0x1d9a0
            pending["parent_words"] = dump(part["parent_matrix"], 16)
            pending["inverse_words"] = dump(part["inverse"], 16)
            pending["world_at_compose"] = dump(part["world"], 16)
        elif line.startswith("SETTER_MESH "):
            require(pending is not None and "event" not in pending, "unexpected mesh publication")
            part = header("SETTER_MESH", "seq ordinal mesh origin event sender broker")
            identity(part, pending, "seq mesh")
            require(part["ordinal"] == 1 and part["origin"] == pending["scene"] + 0x778,
                    "unexpected mesh world source")
            broker = part["broker"] - pending["animesh"]
            require(broker == 0x1be2 and part["event"] == 9 and part["sender"] == pending["scene"],
                    "unexpected IID18 callback route")
            pending.update({name: part[name] for name in ("event", "sender", "origin")})
            pending["broker_rva"] = broker
            pending["world_at_copy"] = dump(part["origin"], 16)
            pending["mesh_at_copy"] = dump(part["mesh"] + 0x164, 16)
            pending["mesh_flags_at_copy"] = dump(part["mesh"] + 0x1fc, 1)
        elif line.startswith("SETTER_END "):
            require(pending is not None, "return without entry")
            last = header("SETTER_END", f"seq phase copies {identities} {state}")
            identity(last, pending, f"seq {identities}")
            require(last["phase"] == 2 + int("fast_rva" in pending)
                    and last["copies"] == int("event" in pending), "missing composition or copy")
            snapshot(last, "end")
            pending["copies"] = last["copies"]
            pending.update({f"{name}_after": last[name] for name in SLOTS.split()})
            rows.append(pending)
            pending = None
        elif line.startswith("SETTER_CAPTURE_DONE "):
            last = header("SETTER_CAPTURE_DONE", "frames")
            require(not complete and pending is None and last["frames"] == len(rows) and rows,
                    "incomplete setter capture")
            complete = True
        elif line.startswith(("SETTER_ANCHOR ", "SETTER_CANDIDATE ")):
            i += 1
        else:
            require(not line.startswith("SETTER_"), "unrecognized setter record")
            i += 1
    require(complete, "missing capture completion")
    return rows


def check_corrupt_copy(path, lines):
    broken = list(lines)
    for i, line in enumerate(broken):
        if line.startswith("SETTER_MESH "):
            broken[i] = line.replace(" ordinal=1 ", " ordinal=3 ", 1)
            break
    else:
        raise ValueError(f"{path}: requires a captured SETTER_MESH record to check corruption")
    try:
        parse(path, broken)
    except ValueError as error:
        if str(error).endswith(": unexpected mesh world source"):
            return
        raise
    raise AssertionError("setter capture accepted a corrupted mesh publication ordinal")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--check-corrupt-copy", action="store_true",
                        help="also check that a changed mesh copy ordinal is rejected")
    args = parser.parse_args()
    lines = args.log.read_text(encoding="utf-8-sig").splitlines()
    rows = parse(args.log, lines)
    if args.check_corrupt_copy:
        check_corrupt_copy(args.log, lines)
    with args.output.open("w", encoding="ascii", newline="") as stream:
        writer = csv.DictWriter(stream, FIELDS, delimiter="\t", lineterminator="\n")
        writer.writeheader()
        for row in rows:
            writer.writerow({name: f"{value:08x}" if isinstance(value, int) and name not in ("seq", "event", "copies")
                             else value for name, value in row.items()})


if __name__ == "__main__":
    main()
