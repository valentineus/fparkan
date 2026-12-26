"""Extract paired AniMesh parent-query and transform-composition operands.

Usage: python -B tools/oracle/animesh_scene_parent_live.py window-native.log scene-parent-live.tsv
"""

import argparse
import csv
from pathlib import Path, PureWindowsPath
import re


WORD = r"[0-9a-fA-F]{8}"
ROW = re.compile(rf"^({WORD})  +({WORD}(?: +{WORD})*)\s*$")
LOAD = re.compile(rf"^ModLoad: ({WORD}) ({WORD})\s+(.+?\.dll)\s*$", re.IGNORECASE)
UNLOAD = re.compile(rf"^Unload module (.+?\.dll) at ({WORD})\s*$", re.IGNORECASE)
FIELDS = (
    "seq owner scene mesh parent vtable getter getter_module getter_rva out query_cw query_sw query_tw "
    "query_mxcsr parent_matrix inverse_matrix dest fast fast_rva compose_cw compose_sw compose_tw "
    "compose_mxcsr request world_at_query ready_at_query parent_words inverse_words "
    "world_at_compose local_after relative_after world_after ready_after mesh_after mesh_flags_after"
).split()


def parse(path):
    lines = path.read_text(encoding="utf-8-sig").splitlines()
    i = 0
    live_modules = {}
    armed = {}
    bind = None
    frame = None
    rows = []
    complete = False

    def require(condition, detail):
        if not condition:
            raise ValueError(f"{path}:{i + 1}: {detail}")

    def header(tag, keys):
        nonlocal i
        bits = {"seq": r"[0-9]+", "frames": r"[0-9]+", "tid": r"[0-9a-fA-F]{1,8}"}
        bits.update({key: r"[0-9a-fA-F]{4}" for key in ("cw", "sw", "tw")})
        pattern = tag + "".join(rf" {key}=({bits.get(key, WORD)})" for key in keys.split())
        match = re.fullmatch(pattern + r"(?: +(.*))?", lines[i])
        require(match is not None, f"bad {tag} header")
        suffix = match.groups()[-1]
        fields = {key: int(value, 10 if key in ("seq", "frames") else 16)
                  for key, value in zip(keys.split(), match.groups()[:-1])}
        if suffix and ROW.fullmatch(suffix):
            lines[i] = suffix
        else:
            require(not suffix or suffix.startswith(("***", "quit:")), f"unknown suffix in {tag}")
            i += 1
        return fields

    def dump_words(address, count):
        nonlocal i
        while i < len(lines) and (lines[i].startswith(("start ", "***"))
                                  or re.match(rf"^{WORD} {WORD} +[A-Za-z_]", lines[i])):
            i += 1
        packet = []
        while len(packet) < count:
            require(i < len(lines), "truncated DWORD dump")
            match = ROW.fullmatch(lines[i])
            require(match is not None, f"bad DWORD dump, found {lines[i]!r}")
            require(int(match[1], 16) == address + 4 * len(packet), "wrong DWORD dump address")
            values = match[2].lower().split()
            require(len(values) == min(4, count - len(packet)), "wrong DWORD dump length")
            packet.extend(values)
            i += 1
        return ",".join(packet)

    def locate(address):
        matches = [(name, address - base) for (name, base), end in live_modules.items() if base <= address < end]
        require(len(matches) == 1, f"address {address:08x} maps to {len(matches)} loaded modules")
        return matches[0]

    def validate_identity(record, keys):
        require(all(record[key] == bind[key] for key in keys.split()), "owner/scene/mesh mismatch")

    while i < len(lines):
        line = lines[i]
        if match := LOAD.fullmatch(line):
            base, end = int(match[1], 16), int(match[2], 16)
            name = PureWindowsPath(match[3]).name.lower()
            live_modules[name, base] = end
            i += 1
        elif match := UNLOAD.fullmatch(line):
            live_modules.pop((PureWindowsPath(match[1]).name.lower(), int(match[2], 16)), None)
            i += 1
        elif line.startswith(("PARENT_CONTROL ", "PARENT_ANIMESH ")):
            tag = line.split()[0]
            name = "control.dll" if tag == "PARENT_CONTROL" else "animesh.dll"
            base = header(tag, "base")["base"]
            require((name, base) in live_modules, f"{tag} disagrees with ModLoad")
            require(frame is None, "module rearmed within a complete trace packet")
            armed[name] = base
            bind = None
        elif line.startswith("PARENT_BIND "):
            require(frame is None and not complete, "rebind inside or after capture")
            bind = header("PARENT_BIND", "animesh owner scene mesh tid")
            require(bind["animesh"] == armed.get("animesh.dll"), "receiver vtable disagrees with ModLoad")
            require(("control.dll", armed.get("control.dll")) in live_modules, "Control no longer loaded")
        elif line.startswith("PARENT_QUERY "):
            require(bind is not None and frame is None and not complete, "unexpected parent query")
            frame = header("PARENT_QUERY", "seq owner scene parent vtable getter out cw sw tw mxcsr")
            require(frame["seq"] == len(rows), "out-of-order query")
            validate_identity(frame, "owner scene")
            frame["getter_module"], frame["getter_rva"] = locate(frame["getter"])
            for name in ("cw", "sw", "tw", "mxcsr"):
                frame[f"query_{name}"] = frame.pop(name)
            frame["request"] = dump_words(frame["owner"] + 0x2e4, 16)
            frame["world_at_query"] = dump_words(frame["scene"] + 0x778, 16)
            frame["ready_at_query"] = dump_words(frame["scene"] + 0x7b8, 1)
        elif line.startswith("PARENT_COMPOSE "):
            require(frame is not None and "fast" not in frame, "unexpected composition")
            item = header("PARENT_COMPOSE", "seq scene parent_matrix inverse_matrix dest fast cw sw tw mxcsr")
            require(item["seq"] == frame["seq"] and item["scene"] == frame["scene"], "compose pairing mismatch")
            require(item["dest"] == frame["scene"] + 0x6f8, "compose writes a different destination")
            module, fast_rva = locate(item["fast"])
            require((module, fast_rva) == ("ngi32.dll", 0x1d9a0), "unexpected FastProc dispatch")
            frame["fast_rva"] = fast_rva
            for name in ("cw", "sw", "tw", "mxcsr"):
                frame[f"compose_{name}"] = item.pop(name)
            frame.update(item)
            frame["parent_words"] = dump_words(frame["parent_matrix"], 16)
            frame["inverse_words"] = dump_words(frame["inverse_matrix"], 16)
            frame["world_at_compose"] = dump_words(frame["scene"] + 0x778, 16)
        elif line.startswith("PARENT_RETURN "):
            require(frame is not None and "fast" in frame, "return without composition")
            item = header("PARENT_RETURN", "seq owner scene mesh")
            require(item["seq"] == frame["seq"], "return pairing mismatch")
            validate_identity(item, "owner scene mesh")
            scene, mesh = item["scene"], item["mesh"]
            frame["mesh"] = mesh
            frame["local_after"] = dump_words(scene + 0x6f8, 16)
            frame["relative_after"] = dump_words(scene + 0x738, 16)
            frame["world_after"] = dump_words(scene + 0x778, 16)
            frame["ready_after"] = dump_words(scene + 0x7b8, 1)
            frame["mesh_after"] = dump_words(mesh + 0x164, 16)
            frame["mesh_flags_after"] = dump_words(mesh + 0x1fc, 1)
            rows.append(frame)
            frame = None
        elif line.startswith("PARENT_CAPTURE_DONE "):
            item = header("PARENT_CAPTURE_DONE", "frames")
            require(not complete and frame is None and item["frames"] == len(rows) and rows, "incomplete capture")
            complete = True
        elif line.startswith(("PARENT_ANCHOR ", "PARENT_CANDIDATE ")):
            i += 1
        else:
            require(not line.startswith("PARENT_"), "unrecognized parent capture record")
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
            writer.writerow({key: f"{value:08x}" if isinstance(value, int) and key != "seq"
                             else value for key, value in row.items()})


if __name__ == "__main__":
    main()
