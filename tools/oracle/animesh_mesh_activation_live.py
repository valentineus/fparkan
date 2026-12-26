"""Extract both AniMesh event 4 calls nested in one owner-activation capture."""

import argparse
from pathlib import Path
import re

from animesh_node_live import check, number, read, word
from animesh_scene_activation_live import TAG as SCENE_TAG, extract as extract_scene, status
from control_first_attachment_live import fields
from control_pose_support_live import memory


TAG = re.compile(r"\bMESH_ACTIVATION_([A-Z0-9_]+)\s+(?=(?:seq=[01] |base=[0-9a-f]+ ))")
RVAS = {
    "ENTRY": 0x6fc0, "ZERO_SHADE": 0x7074, "ZERO_SELECTOR": 0x7095, "ZERO_RETURN": 0x70b1,
    "POSITIVE_BOUNDS": 0x70c2, "POSITIVE_CACHE": 0xaf33, "POSITIVE_SCAN": 0xb000,
    "POSITIVE_AF10": 0x70c9, "POSITIVE_CLASS": 0x70f1, "LIGHT": 0x7113,
    "POSITIVE_SETTINGS": 0x71bf, "POSITIVE_RETURN": 0x723e,
}
STATE = ("ENTRY", "ZERO_RETURN", "POSITIVE_BOUNDS", "POSITIVE_CACHE", "POSITIVE_AF10", "POSITIVE_RETURN")
VALUES = {
    "ENTRY": ("payload", "eax"), "ZERO_SHADE": ("shade",), "ZERO_SELECTOR": ("eax",),
    "POSITIVE_CLASS": ("kind", "active"), "LIGHT": ("row", "handle"),
    "POSITIVE_SETTINGS": ("eax", "value"), "POSITIVE_RETURN": ("eax", "global"),
}
ZERO = ("ENTRY", "CELL", "ZERO_SHADE", "ZERO_SELECTOR", "ZERO_RETURN", "CELL")
NONZERO = ("ENTRY", "CELL", "POSITIVE_BOUNDS", "CELL", "POSITIVE_CACHE", "CELL",
           "POSITIVE_SCAN", "POSITIVE_AF10", "CELL", "POSITIVE_CLASS", *(["LIGHT"] * 8),
           "POSITIVE_SETTINGS", "POSITIVE_RETURN", "CELL")
LAYOUT = (("INTERFACES", 0x1c, 10), ("ROOT", 0x164, 16), ("TABLE", 0x1d4, 4),
          ("CACHE", 0x1fc, 2), ("LIGHT_HANDLES", 0x24c, 8))


def data(body, line_count):
    return memory("\n".join(body.splitlines()[:line_count]))


def extract(source):
    extract_scene(source)
    matches = list(TAG.finditer(source))
    check(tuple(match[1] for match in matches) == ZERO + NONZERO, "missing or disordered mesh event 4 markers")
    headers = [fields(source[match.end():].split("\n", 1)[0]) for match in matches]
    joins = {}
    for match in SCENE_TAG.finditer(source):
        if match[1] == "SLOT":
            values = fields(source[match.end():].split("\n", 1)[0])
            joins[number(values, "seq"), number(values, "index")] = (match.start(), values)
    first = headers[0]
    mesh = word(first, "mesh")
    scene = word(first, "scene")
    base = word(first, "eip") - RVAS["ENTRY"]
    check(all((mesh, scene, base)) and base & 0xffff == 0, "invalid mesh event identity")
    output = []
    base_ngi = None
    prepass = re.search(r"\bPLACEMENT_9510 seq=1 mesh=([0-9a-f]{8}) scene=([0-9a-f]{8})\b", source)
    check(prepass is not None and (int(prepass[1], 16), int(prepass[2], 16)) == (mesh, scene) and
          matches[len(ZERO)].start() < prepass.start() < matches[len(ZERO) + 2].start(),
          "first bounds pass does not belong to the nonzero mesh event")
    for seq, (begin, end) in enumerate(((0, len(ZERO)), (len(ZERO), len(matches)))):
        in_pos, incoming = joins[seq, 0]
        out_pos, following = joins[seq, 1]
        entry = headers[begin]
        payload = word(entry, "payload")
        check(in_pos < matches[begin].start() < matches[end - 1].start() < out_pos and
              word(incoming, "recv") == mesh + 4 and word(incoming, "handler") == base + 0x75b0 and
              word(incoming, "payload") == payload == word(following, "payload") and
              word(entry, "scene") == scene == word(incoming, "scene") and
              word(entry, "tid") == word(first, "tid") == word(incoming, "tid") and
              word(entry, "sp") == word(first, "sp") != 0 and number(entry, "event") == 4 and
              word(entry, "caller") == base + 0x1abc and status(entry) == status(incoming),
              f"mesh event 4 sequence {seq} does not match scene slot +140")
        snapshots, lights = {}, []
        for index in range(begin, end - 1):
            match = matches[index]
            name, value = match[1], headers[index]
            if name == "CELL":
                continue
            body = source[match.end():matches[index + 1].start()].partition("\n")[2]
            check(number(value, "seq") == seq and word(value, "mesh") == mesh and
                  word(value, "eip") == base + RVAS[name], f"invalid {name} identity")
            extra = VALUES.get(name, ("eax",))
            output.append((name, [seq, *status(value), *(word(value, key) for key in extra)]))
            if name in ("POSITIVE_SCAN", "POSITIVE_AF10"):
                backing, count, cap = word(value, "rows"), number(value, "count"), number(value, "cap")
                check(0 <= count <= min(cap, 32) and (not cap or backing), f"invalid {name} row header")
                output.append(("ROW_HEADER", [backing, count, cap]))
                row_dump = data(body, count)
                rows = [read(row_dump, backing + row * 16, 4) for row in range(count)]
                output.extend(("ROW", row) for row in rows)
                if name == "POSITIVE_SCAN":
                    scan_table, scan_rows = [backing, count, cap], rows
                else:
                    check([backing, count, cap] == scan_table and word(value, "eax") == count and
                          all(before[1:] == after[1:] for before, after in zip(scan_rows, rows)),
                          "AF10 stamping changed the row header or the other columns")
            if name in STATE:
                row_lines = number(value, "count") if name == "POSITIVE_AF10" else 0
                snapshot = data(body, 11 + row_lines)
                snapshots[name] = {label: read(snapshot, mesh + offset, size) for label, offset, size in LAYOUT}
                cell = headers[index + 1]
                ngi = word(cell, "base")
                if base_ngi is None:
                    base_ngi = ngi
                check(ngi and ngi == base_ngi and ngi & 0xffff == 0, "Ngi32 changed during mesh activation")
                output.append(("CELL", [word(cell, "raw")]))
                output.extend(snapshots[name].items())
                if name in ("POSITIVE_AF10", "POSITIVE_RETURN"):
                    check(snapshots[name]["TABLE"][1:] == scan_table, "row header disagrees with the mesh snapshot")
            if name == "ZERO_SHADE":
                output.append(("QUERIES", read(data(body, 2), mesh + 0x1c, 8)))
            if name == "ZERO_SELECTOR":
                matrix = word(value, "matrix")
                check(word(value, "scene") == scene and matrix == scene + 0x778, "wrong selector2 matrix alias")
                selector = read(data(body, 4), matrix, 16)
                output.append(("SELECTOR2", selector))
            if name == "POSITIVE_CLASS":
                check(word(value, "scene") == scene and word(value, "kind") in (2, 3, 4) and
                      word(value, "active") == 1, "capture does not cover active scene lights")
            if name == "LIGHT":
                row = len(lights)
                manager = snapshots["POSITIVE_AF10"]["INTERFACES"][3]
                direction = word(value, "direction")
                check(manager and manager == word(value, "manager") == word(joins[seq, 10][1], "recv") and
                      number(value, "row") == row and direction == base + 0x25ef8 + 12 * row,
                      "invalid event 4 light allocation")
                lights.append(word(value, "handle"))
                output.append(("DIRECTION", read(data(body, 1), direction, 3)))
            if name == "POSITIVE_SETTINGS":
                settings_value = word(value, "value")
            if name == "POSITIVE_RETURN":
                check(snapshots[name]["LIGHT_HANDLES"] == lights and
                      (snapshots[name]["CACHE"][1] >> 8) & 0xff == 1 and
                      word(value, "global") == (1 if settings_value else 2), "event 4 writes disagree with callback results")
            if name == "ZERO_RETURN":
                check(word(value, "eax") == mesh and snapshots[name]["ROOT"] == selector and
                      snapshots[name]["INTERFACES"][0] == scene, "zero event 4 did not retain its scene result")
        returned = headers[end - 2]
        check(status(returned) == status(following) and word(returned, "eax") == word(following, "eax"),
              f"mesh event 4 sequence {seq} return differs at the outer slot")
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        check(args.capture.resolve() != args.output.resolve() and
              not (args.output.exists() and args.output.samefile(args.capture)), "capture and output paths must differ")
        rows = extract(args.capture.read_text(encoding="utf-8-sig"))
        args.output.write_text("".join(name + "\t" + "\t".join(f"{value:08x}" for value in values) + "\n"
                                      for name, values in rows), encoding="ascii")
    except (OSError, KeyError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
