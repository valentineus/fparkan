"""Normalize the initial placement and attached camera observation to one TSV row.

Usage: python -B tools/oracle/animesh_initial_placement_live.py window-native.log initial-placement.tsv [--owner]
"""

import argparse
import csv
from pathlib import Path
import re


WORD = r"[0-9a-fA-F]{8}"
LOG_LINE = re.compile(r"PLACEMENT_([A-Z0-9_]+) ((?:[a-z_0-9]+=[a-fA-F0-9,]+ ?)+)$")
DWORDS = re.compile(rf"^({WORD})\s+({WORD}) +({WORD}) +({WORD}) +({WORD})\s*$")


def parse(path, include_owner=False):
    lines = path.read_text(encoding="utf-8-sig", errors="replace").splitlines()
    events = {}
    for i, line in enumerate(lines):
        if include_owner and line.startswith("OWNER_"):
            entries = [pair.split("=", 1) for pair in line.split()[1:]]
            values = dict(entries)
            if len(values) != len(entries):
                raise ValueError("duplicate owner field")
            events.setdefault(line.split()[0], []).append((i, values))
        match = LOG_LINE.search(line)
        if match:
            entries = [pair.split("=") for pair in match[2].split()]
            values = dict(entries)
            if len(values) != len(entries):
                raise ValueError("duplicate placement field")
            events.setdefault(match[1], []).append((i, values))

    def require(condition, detail):
        if not condition:
            raise ValueError(f"{path}: {detail}")

    def one(tag):
        matching = events.get(tag, [])
        require(len(matching) == 1, f"expected one {tag}, found {len(matching)}")
        return matching[0]

    def word(fields, name, base=16):
        require(name in fields, f"missing field {name}")
        return int(fields[name], base)

    def matrix(first_line, address):
        words = []
        for i in range(4):
            line = first_line + i
            require(line < len(lines), "truncated matrix dump")
            row = DWORDS.fullmatch(lines[line])
            require(row is not None and int(row[1], 16) == address + i * 16,
                    f"invalid matrix dump at line {line + 1}")
            words.extend(int(value, 16) for value in row.groups()[1:])
        return words

    ray_start, request = one("GROUND_IN")
    hit_line, hit = one("GROUND_HIT")
    contact_line, contact = one("GROUND_CONTACT")
    add_line, add = one("GROUND_RESULT")
    store_line, store = one("GROUND_STORED")
    state_line, state = one("SCENE_ID_IN")
    set_line, scene_set = one("SCENE_SET_IN")
    scene_out_line, scene_out = one("SCENE_SET_OUT")
    first = events.get("9510", [])
    child_line, child = one("CHILD")
    bound_line, bound = one("CHILD_BOUND")
    qi_line, qi = one("CAMERA_QI8")
    camera_end_line, camera_end = one("CAMERA_END")
    done_line, done = one("DONE")

    require(len(first) == 6, f"expected six 9510 calls, found {len(first)}")
    require(ray_start < hit_line < contact_line < add_line < store_line < state_line
            < set_line < scene_out_line < first[0][0] < first[1][0]
            < child_line < bound_line < qi_line < camera_end_line < first[2][0]
            < first[3][0] < first[4][0] < first[5][0] < done_line,
            "unexpected placement or camera callback order")

    row = word(request, "row")
    require(row == word(add, "row") == word(store, "row"), "different mission row at ground store")
    tma = matrix(ray_start + 1, row + 4)
    grounded = matrix(store_line + 1, row + 4)
    placement = matrix(set_line + 1, word(scene_set, "matrix"))
    world = matrix(scene_out_line + 1, word(scene_out, "world"))
    local = matrix(scene_out_line + 5, word(scene_out, "local"))
    mesh = word(first[0][1], "mesh")
    root_world = matrix(first[0][0] + 1, mesh + 0x164)
    require([tma[3], tma[7]] == [word(request, "x"), word(request, "y")],
            "ground request uses a different placement")
    require(tma[:11] == grounded[:11] and tma[12:] == grounded[12:],
            "ground store changed other matrix words")
    require(word(store, "z") == grounded[11], "stored Z disagrees with the matrix dump")
    require(grounded == placement == world == local == root_world, "placement differs before first 9510")
    require(word(hit, "eax") != 0, "missing ground contact")

    scene = word(state, "scene")
    require(scene == word(state, "arg_receiver") == word(scene_set, "scene")
            == word(scene_out, "scene") == word(child, "parent") == word(done, "scene"),
            "scene receiver changed")
    require(word(state, "arg_value") == word(scene_set, "id"), "scene ID write did not reach the setter")
    require(word(scene_set, "parent_arg") != 0 and word(scene_set, "joint_arg") == 0xFFFFFFFF
            and word(scene_set, "selector") == 0 and word(scene_out, "parent") == 0,
            "expected selector 0 before parent attachment")
    for seq, ((_, current), node_count, child_count) in enumerate(
        zip(first, (16, 25, 28, 31, 32, 33), (0, 0, 1, 1, 1, 1)), start=1
    ):
        require([word(current, key, 10) for key in ("seq", "parts", "nodes", "children")]
                == [seq, seq, node_count, child_count], "wrong first 9510 progression")
        require(word(current, "mesh") == mesh and word(current, "scene") == scene
                and word(current, "world_z") == grounded[11], "prepass belongs to a different placement")
    require(word(done, "prepasses", 10) == len(first), "completion count differs")

    receiver = word(child, "candidate")
    camera = word(qi, "camera")
    device = word(qi, "device")
    owner = word(child, "owner")
    terrain_base = word(child, "table") - 0x66558
    require(terrain_base + 0x55380 == word(child, "query_joint"), "wrong camera child vtable")
    require(word(child, "after_prepass", 10) == 2 and word(child, "count", 10) == 1
            and word(bound, "class", 10) == 4, "wrong child insertion boundary")
    require(receiver == word(bound, "child") == word(qi, "wrapper") == word(camera_end, "wrapper")
            == word(camera_end, "target_wrapper") == word(done, "child"), "wrong camera scene receiver")
    require(camera + 4 == receiver and word(qi, "eax") != 0
            and camera == word(camera_end, "camera") == word(camera_end, "target_camera")
            == word(done, "camera"), "wrong IID 8 camera result")
    require(owner == word(bound, "owner") == word(qi, "owner") and
            device == word(camera_end, "device") == word(done, "device")
            and word(qi, "slot") == device + 0xD8, "wrong physical device receiver")

    def to_hex(words):
        return ",".join(f"{value:08x}" for value in words)

    result = {
        "scene": f"{scene:08x}",
        "mesh": f"{mesh:08x}",
        "owner": f"{owner:08x}",
        "scene_id_before": state["old"],
        "scene_id_set": state["arg_value"],
        "ground_x": request["x"],
        "ground_y": request["y"],
        "ground_probe_z": hit["ray_z"],
        "ground_flags": hit["flags"],
        "ground_dispatch": hit["dispatch"],
        "ground_eax": hit["eax"],
        "ground_z": contact["z"],
        "ground_add": add["addition"],
        "ground_cw": add["cw"],
        "ground_sw": add["sw"],
        "ground_tw": add["tw"],
        "store_sw": store["sw"],
        "store_tw": store["tw"],
        "tma_matrix": to_hex(tma),
        "grounded_matrix": to_hex(grounded),
        "create_matrix": to_hex(placement),
        "local_matrix": to_hex(local),
        "world_matrix": to_hex(world),
        "mesh_root_world": to_hex(root_world),
        "scene_parent": scene_set["parent_arg"],
        "scene_joint": scene_set["joint_arg"],
        "scene_selector": scene_set["selector"],
        "child_scene": f"{receiver:08x}",
        "child_insert_return": child["caller"],
        "child_joint_dispatch": child["query_joint"],
        "child_after_prepass": child["after_prepass"],
        "camera_device": f"{device:08x}",
        "camera_interface": f"{camera:08x}",
        "camera_qi8_eax": qi["eax"],
    }

    if not include_owner:
        return result

    # +0x778d0, +0x1fb0 and the first +0x9510 refer to one physical owner.
    def record(start, address, size):
        words = []
        while len(words) < size:
            line = start + len(words) // 4
            require(line < len(lines), "truncated owner data")
            values = lines[line].split()
            count = min(4, size - len(words))
            require(len(values) == count + 1 and all(re.fullmatch(WORD, v) for v in values)
                    and int(values[0], 16) == address + len(words) * 4,
                    f"invalid owner dump at line {line + 1}")
            words.extend(int(value, 16) for value in values[1:])
        return words

    def fp(fields):
        return to_hex(word(fields, name) for name in ("cw", "sw", "tw", "mxcsr"))

    row_line, header = one("OWNER_GROUND_ROW")
    create_line, create = one("OWNER_CREATE")
    base_line, base = one("OWNER_BASE")
    mesh_line, mesh_before = one("OWNER_MESH_ROOT")
    snapshots = events.get("OWNER_SCENE", [])
    require(len(snapshots) == 9, "missing live scene boundaries")
    require(ray_start < row_line < hit_line < store_line < create_line < base_line < state_line
            and set_line < snapshots[0][0] < mesh_line < snapshots[1][0] < scene_out_line
            < snapshots[2][0] < first[0][0], "wrong owner callback order")
    require(word(base, "parent") == word(base, "child_count") == 0
            and word(base, "state") == word(state, "old")
            and word(state, "parent") == 0, "wrong initial scene")
    raw = record(row_line + 1, row, 28)
    require(raw[1:17] == tma and word(header, "base") == row == word(create, "row")
            and word(create, "matrix") == row + 4, "wrong creation row")
    require([word(create, name) for name in ("resource", "raw", "clan", "argument", "outer")]
            == [raw[23], raw[20], raw[21], raw[27], word(header, "outer")],
            "wrong creation arguments")
    contact_base = int(lines[contact_line + 1].split()[0], 16)
    hit_words = record(contact_line + 1, contact_base, 9)
    require(hit_words[5:8] == [tma[3], tma[7], word(contact, "z")], "wrong contact position")
    ani = word(base, "slot38") - 0x1A80
    require((word(base, "scene"), word(mesh_before, "mesh"), word(mesh_before, "getter"))
            == (scene, mesh, ani + 0x2470), "wrong scene interface")
    initial = record(mesh_line + 1, mesh + 0x164, 16)
    before = snapshots[0][1]
    receivers = [int(value, 16) for value in before["subs"].split(",")]
    require(len(receivers) == len(set(receivers)) == 3 and receivers[2] != 0
            and receivers[0] == mesh + 4 and receivers[1] == owner,
            "wrong subscribers")
    require(word(snapshots[2][1], "pc") == word(before, "pc") + 3
            and word(snapshots[1][1], "pc") == ani + 0x72BD, "wrong mesh notification")
    for i, (line, snap) in enumerate(snapshots):
        require(word(snap, "source") == scene and snap["subs"] == before["subs"]
                and word(snap, "state") == word(state, "arg_value")
                and word(snap, "joint") == 0xFFFFFFFF, "scene identity changed")
        require(word(snap, "parent") == (0 if i < 3 else word(scene_set, "parent_arg")),
                "wrong attachment time")
        matrices = record(line + 1, scene + 0x6F8, 48)
        if i == 0:
            result["scene_before"] = to_hex(matrices)
        else:
            require(matrices == placement * 3, "inconsistent scene matrices")
        if i < 3:
            require(word(snap, "children") == 0 and word(snap, "provider") == word(before, "provider")
                    and word(snap, "ready") == word(before, "ready"), "setter scene changed")
        else:
            require(word(snap, "pc") == ani + 0x9510 and line == first[i - 3][0] + (5 if i == 3 else 1)
                    and word(snap, "children") == word(first[i - 3][1], "children", 10),
                    "wrong bounds entry")
    result.update({
        "row": to_hex(raw),
        "game": header["game"], "context": header["context"],
        "update": header["update"], "game_bytes": header["bytes"], "outer": header["outer"],
        "probe_fp": fp(header), "contact": to_hex(hit_words),
        "hit_sw": hit["sw"], "hit_tw": hit["tw"],
        "create_args": to_hex(word(create, field) for field in
                              ("resource", "raw", "one", "outer", "argument", "flags", "clan")),
        "create_fp": fp(create), "setter_fp": fp(before),
        "notification_fp": fp(snapshots[1][1]), "return_fp": fp(snapshots[2][1]),
        "setter_input": scene_set["matrix"], "source": before["source"],
        "subscribers": before["subs"], "provider": before["provider"],
        "ready_before": before["ready"], "ready_after": snapshots[2][1]["ready"],
        "root_before": to_hex(initial), "mesh_flags_before": mesh_before["before"],
    })
    return result


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("log", type=Path)
    cli.add_argument("tsv", type=Path)
    cli.add_argument("--owner", action="store_true", help="include raw creation and scene inputs")
    args = cli.parse_args()
    try:
        if (args.log.resolve() == args.tsv.resolve() or
                (args.tsv.exists() and args.log.samefile(args.tsv))):
            raise ValueError("capture and output paths must differ")
        row = parse(args.log, args.owner)
    except (OSError, ValueError, KeyError, IndexError) as error:
        cli.exit(1, f"{error}\n")
    with args.tsv.open("w", encoding="ascii", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=row, delimiter="\t", lineterminator="\n")
        writer.writeheader()
        writer.writerow(row)


if __name__ == "__main__":
    main()
