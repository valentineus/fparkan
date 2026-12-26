"""Normalize paired SCENE_ENTER/MESH/RETURN records from the AniMesh observer.

Usage: python -B tools/oracle/animesh_scene_live.py window-native.log scene-transform-live.tsv
"""

import argparse
import csv
from pathlib import Path
import re


WORD = r"[0-9a-fA-F]{8}"
COUNT = r"[0-9]+"
ROW = re.compile(rf"^({WORD})  +({WORD}(?: +{WORD})*)\s*$")
FIELDS = (
    "seq image owner scene mesh parent joint listener event sender broker_rva "
    "request local_before relative_before world_before ready_before mesh_before mesh_flags_before "
    "source_at_copy mesh_at_copy mesh_flags_at_copy "
    "local_after relative_after world_after ready_after mesh_after mesh_flags_after"
).split()


def parse(path):
    lines = path.read_text(encoding="utf-8-sig").splitlines()
    i = 0
    bound = None
    frame = None
    complete = False
    rows = []

    def require(condition, description):
        if not condition:
            raise ValueError(f"{path}:{i + 1}: {description}")

    def read_header(tag, fields):
        nonlocal i
        header = re.escape(tag) + "".join(rf" {name}=({pattern})" for name, pattern in fields)
        match = re.match(header + r"(?: +(.*))?$", lines[i])
        require(match is not None, f"invalid {tag} header")
        inline = match.groups()[-1]
        result = {name: int(value, 10 if pattern == COUNT else 16)
                  for (name, pattern), value in zip(fields, match.groups()[:-1])}
        if inline and ROW.fullmatch(inline):
            lines[i] = inline
        else:
            require(not inline or inline.startswith(("***", "quit:")), f"unexpected {tag} suffix")
            i += 1
        return result

    def words(address, count):
        nonlocal i
        values = []
        while len(values) < count:
            require(i < len(lines), "truncated DWORD dump")
            match = ROW.fullmatch(lines[i])
            require(match is not None, "malformed DWORD dump")
            require(int(match[1], 16) == address + 4 * len(values), "wrong DWORD dump address")
            columns = match[2].lower().split()
            require(len(columns) == min(4, count - len(values)), "wrong DWORD dump length")
            values.extend(columns)
            i += 1
        return ",".join(values)

    identities = [("owner", WORD), ("scene", WORD), ("mesh", WORD)]
    while i < len(lines):
        if lines[i].startswith("SCENE_"):
            require(not complete, "records after capture completion")
        if lines[i].startswith("SCENE_IMAGE "):
            require(frame is None, "Control rearmed within a packet")
            read_header("SCENE_IMAGE", [("control", WORD)])
            bound = None
        elif lines[i].startswith("SCENE_BIND "):
            require(frame is None, "binding changed within a packet")
            bound = read_header("SCENE_BIND", [("animesh", WORD), *identities, ("tid", r"[0-9a-fA-F]{1,8}")])
        elif lines[i].startswith("SCENE_ENTER "):
            require(bound and frame is None, "ENTER without binding or interrupted packet")
            frame = read_header("SCENE_ENTER", [("seq", COUNT), *identities, ("parent", WORD),
                                                ("joint", WORD), ("listener", WORD)])
            require(frame["seq"] == len(rows), "unexpected packet sequence")
            require(all(frame[key] == bound[key] for key, _ in identities), "ENTER changed identity")
            scene, mesh = frame["scene"], frame["mesh"]
            frame["image"] = bound["animesh"]
            frame["request"] = words(frame["owner"] + 0x2e4, 16)
            frame["local_before"] = words(scene + 0x6f8, 16)
            frame["relative_before"] = words(scene + 0x738, 16)
            frame["world_before"] = words(scene + 0x778, 16)
            frame["ready_before"] = words(scene + 0x7b8, 1)
            frame["mesh_before"] = words(mesh + 0x164, 16)
            frame["mesh_flags_before"] = words(mesh + 0x1fc, 1)
        elif lines[i].startswith("SCENE_MESH "):
            require(frame and "event" not in frame, "unexpected mesh publication")
            at = read_header("SCENE_MESH", [("seq", COUNT), ("ordinal", COUNT), ("mesh", WORD),
                                            ("origin", WORD), ("event", COUNT), ("sender", WORD), ("broker", WORD)])
            require(at["seq"] == frame["seq"] and at["ordinal"] == 1, "MESH sequence mismatch")
            require(at["mesh"] == frame["mesh"] and at["sender"] == frame["scene"], "MESH changed identity")
            require(at["origin"] == frame["scene"] + 0x778, "MESH read from a different getter output")
            require(frame["listener"] == frame["mesh"] + 4, "unknown IID18 listener address")
            frame["event"], frame["sender"] = at["event"], at["sender"]
            frame["broker_rva"] = at["broker"] - frame["image"]
            require(frame["broker_rva"] == 0x1be2, "unexpected listener slot")
            frame["source_at_copy"] = words(at["origin"], 16)
            frame["mesh_at_copy"] = words(at["mesh"] + 0x164, 16)
            frame["mesh_flags_at_copy"] = words(at["mesh"] + 0x1fc, 1)
        elif lines[i].startswith("SCENE_RETURN "):
            require(frame is not None, "return without entry")
            at = read_header("SCENE_RETURN", [("seq", COUNT), ("copies", COUNT), *identities])
            require(at["seq"] == frame["seq"], "RETURN sequence mismatch")
            require(all(at[key] == frame[key] for key, _ in identities), "RETURN changed identity")
            require(at["copies"] == int("event" in frame), "missing or unexpected publication before RETURN")
            require(words(frame["owner"] + 0x2e4, 16) == frame["request"], "owner matrix changed during setter")
            scene, mesh = frame["scene"], frame["mesh"]
            frame["local_after"] = words(scene + 0x6f8, 16)
            frame["relative_after"] = words(scene + 0x738, 16)
            frame["world_after"] = words(scene + 0x778, 16)
            frame["ready_after"] = words(scene + 0x7b8, 1)
            frame["mesh_after"] = words(mesh + 0x164, 16)
            frame["mesh_flags_after"] = words(mesh + 0x1fc, 1)
            rows.append(frame)
            frame = None
        elif lines[i].startswith("SCENE_CAPTURE_DONE "):
            result = read_header("SCENE_CAPTURE_DONE", [("frames", COUNT)])
            require(frame is None and result["frames"] == len(rows) and rows, "incomplete capture")
            complete = True
        else:
            require(not lines[i].startswith("SCENE_"), "unrecognized scene record")
            i += 1
    require(complete, "missing capture completion")
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    if args.log.resolve() == args.output.resolve() or (args.output.exists() and args.log.samefile(args.output)):
        parser.error("capture and export must be different files")
    rows = parse(args.log)
    with args.output.open("w", encoding="ascii", newline="") as stream:
        writer = csv.DictWriter(stream, FIELDS, delimiter="\t", lineterminator="\n")
        writer.writeheader()
        for row in rows:
            writer.writerow({key: f"{value:08x}" if isinstance(value, int) and key not in ("seq", "event")
                             else value for key, value in row.items()})


if __name__ == "__main__":
    main()
