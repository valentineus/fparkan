"""Extract the two AutoDemo sphere and grid inputs for a headless 13530 fixture."""

import argparse
from pathlib import Path
import re
import struct

from animesh_pose_pivot_live import Record


MARKERS = re.compile(r"(?<!\S)PHASE_SW_([A-Z_]+) ([^\r\n]*)")
GRID_MARKERS = re.compile(r"(?<!\S)LANDSCAPE_GRID_([A-Z_]+) ([^\r\n]*)")
DECIMAL = {"pair", "event", "stage", "index", "count", "capacity", "events", "outstanding", "x0", "x1", "y0", "y1"}


def extract(text):
    calls = []
    current = None
    for line, raw in enumerate(text.splitlines(), 1):
        marker = MARKERS.search(raw)
        if marker is None:
            if current is not None:
                current.body(raw)
            continue
        name, source = marker.groups()
        if name not in {"SPHERE_IN", "TERRAIN_SPHERE", "DONE"}:
            current = None
            continue
        current = Record(name, line)
        calls.append(current)
        for token in source.removesuffix("quit:").strip().split():
            key, bits = token.split("=", 1)
            if key in current.fields:
                raise ValueError(f"line {line}: duplicate {key}")
            current.fields[key] = int(bits, 10 if key in {"seq", "kind", "selector", "count", "outstanding"} else 16)
    if [call.kind for call in calls] != ["SPHERE_IN", "TERRAIN_SPHERE"] * 2 + ["DONE"]:
        raise ValueError("expected two paired mode-2 sphere calls and their completion marker")
    if calls[-1].fields != {"count": 2, "outstanding": 0}:
        raise ValueError("incomplete boundary capture")

    mesh = calls[0].fields["mesh"]
    parent = calls[1].fields["parent"]
    child = calls[1].fields["child"]
    grid_ptr = calls[1].fields["grid"]
    grid = calls[1].words(grid_ptr, 9)
    sphere = calls[0].words(mesh + 0x114, 4)
    roots = []
    for seq, (before, after) in enumerate(zip(calls[:4:2], calls[1:4:2])):
        if any(before.fields[key] != expected for key, expected in {
            "seq": seq, "mesh": mesh, "receiver": mesh + 4, "selector": 2,
            "cw": 0x007F, "sw": 0x0020, "tw": 0xFFFF, "mxcsr": 0x1FA2,
        }.items()):
            raise ValueError(f"line {before.line}: unexpected sphere entry")
        if any(after.fields[key] != expected for key, expected in {
            "seq": seq, "parent": parent, "child": child, "grid": grid_ptr, "kind": 1,
            "output": before.fields["output"], "eax": sphere[3],
            "cw": 0x007F, "sw": 0x0020, "tw": 0xFFFF, "mxcsr": 0x1FA2,
        }.items()):
            raise ValueError(f"line {after.line}: unexpected sphere return")
        if after.words(after.fields["output"], 4)[-1] != sphere[3]:
            raise ValueError(f"line {after.line}: sphere radius changed")
        if before.words(mesh + 0x114, 4) != sphere or after.words(grid_ptr, 9) != grid:
            raise ValueError(f"line {before.line}: bound or grid changed between calls")
        roots.extend(before.words(mesh + 0x164, 16))
    if grid[7:] != [8, 8]:
        raise ValueError("headless fixture requires the captured 8 by 8 grid")
    # The test owns its initial row contents and uses synthetic event-0 entry SW.
    return [grid[1], grid[2], *grid[5:9], 0x0120, 0x0020, 0x1FA2, *sphere, *roots]


def grid_records(text):
    current = None
    for line, raw in enumerate(text.splitlines(), 1):
        marker = GRID_MARKERS.search(raw)
        if marker is None:
            if current is not None:
                current.body(raw)
            continue
        if current is not None:
            yield current
        tag, fields = marker.groups()
        current = Record(tag, line)
        for token in fields.removesuffix("quit:").strip().split():
            key, value = token.split("=", 1)
            if key in current.fields:
                raise ValueError(f"line {line}: duplicate {key}")
            current.fields[key] = int(value, 10 if key in DECIMAL else 16)
    if current is not None:
        yield current


def required(stream, name, **identity):
    current = next(stream, None)
    if current is None:
        raise ValueError(f"missing {name}")
    if current.kind != name or any(current.fields.get(key) != value for key, value in identity.items()):
        raise ValueError(f"line {current.line}: unexpected {current.kind}, expected {name} {identity}")
    return current


def grid_values(record, names):
    return [record.fields[key] for key in names.split()]


def grid_snapshot(stream, pair, event, stage, rows, indexes):
    recorded = required(stream, "DESCRIPTORS", pair=pair, event=event, stage=stage, rows=rows)
    descriptors = recorded.words(rows, 64 * 3)
    storage = []
    for index in indexes:
        ptr, count, cap = descriptors[index * 3:(index + 1) * 3]
        backing = required(stream, "ROW", pair=pair, event=event, stage=stage, index=index,
                           data=ptr, count=count, capacity=cap)
        if count > cap or cap > 512 or (cap and not ptr):
            raise ValueError(f"line {backing.line}: invalid row descriptor")
        storage.extend([index, ptr, count, cap, *backing.words(ptr, cap)])
    return descriptors, storage


def grid_capture_event(stream, before, pair, event, owner, child, mesh, parent):
    if grid_values(before, "pair event parent child") != [pair, event, parent, child]:
        raise ValueError(f"line {before.line}: different parent event")
    area, kind = grid_values(before, "area scene_class")
    if not area or kind != 4:
        raise ValueError(f"line {before.line}: unsupported scene class or area")
    query = required(stream, "QUERY", pair=pair, event=event, scene=child, peer=mesh + 4)
    if not query.fields["eax"]:
        raise ValueError(f"line {query.line}: missing live sphere interface")
    sphere = required(stream, "SPHERE", pair=pair, event=event)
    dimensions = required(stream, "RANGE", pair=pair, event=event)
    grid, rows, x0, x1, y0, y1 = grid_values(dimensions, "grid rows x0 x1 y0 y1")
    geometry = dimensions.words(grid, 9)
    if geometry[7:9] != [8, 8] or not (0 <= x0 <= x1 < 8 and 0 <= y0 <= y1 < 8):
        raise ValueError(f"line {dimensions.line}: unsupported grid or cell range")
    indexes = [x * 8 + y for x in range(x0, x1 + 1) for y in range(y0, y1 + 1)]
    pre_descriptors, pre_storage = grid_snapshot(stream, pair, event, 4, rows, indexes)
    after = required(stream, "TERRAIN_OUT", pair=pair, event=event, parent=parent, child=child)
    post_descriptors, post_storage = grid_snapshot(stream, pair, event, 5, rows, indexes)
    for index in set(range(64)) - set(indexes):
        fields = slice(index * 3, (index + 1) * 3)
        if pre_descriptors[fields] != post_descriptors[fields]:
            raise ValueError(f"line {after.line}: modified descriptor outside the bounds")
    if any(record.fields["cw"] != 0x007F or record.fields["tw"] != 0xFFFF
           for record in (before, query, sphere, after)):
        raise ValueError(f"line {before.line}: unsupported x87 state")
    sphere_local = before.words(mesh + 0x114, 4)
    sphere_world = sphere.words(sphere.fields["output"], 4)
    if sphere.fields["eax"] != sphere_local[3] or sphere_world[3] != sphere_local[3]:
        raise ValueError(f"line {sphere.line}: sphere radius differs from the original call's return")
    header = [owner, child, mesh, parent, area, grid, rows, kind, *grid_values(query, "eax peer"),
              x0, x1, y0, y1, *grid_values(before, "cw sw tw mxcsr errno"),
              *grid_values(after, "cw sw tw mxcsr errno eax"), sphere.fields["eax"],
              *sphere_local, *before.words(mesh + 0x164, 16), *sphere_world]
    assert len(header) == 50
    return [header, geometry, pre_descriptors, post_descriptors, pre_storage, post_storage]


def extract_grid(text):
    stream = iter(grid_records(text))
    binding = next(stream, None)
    if binding is not None and binding.kind == "HANDOFF":
        binding = next(stream, None)
    if binding is None or binding.kind != "LATE_BIND":
        raise ValueError("missing validated Control scene registration")
    owner, scene, mesh, control, handler = grid_values(binding, "owner scene mesh control event_handler")
    if not all((owner, scene, mesh, control)) or handler != control + 0x314F0:
        raise ValueError(f"line {binding.line}: unexpected Control dispatch")
    pairs = []
    for record in stream:
        if record.kind == "PHASE":
            record = required(stream, "SETTER_IN", pair=len(pairs), scene=scene)
        if record.kind == "DONE":
            if record.fields != {"count": len(pairs), "outstanding": 0} or len(pairs) != 2:
                raise ValueError("incomplete landscape grid capture")
            break
        if record.kind != "SETTER_IN" or grid_values(record, "pair scene input") != [len(pairs), scene, owner + 0x2E4]:
            raise ValueError(f"line {record.line}: missing owner scene setter")
        pair = len(pairs)
        parent = record.fields["parent"]
        first = next(stream, None)
        if first is not None and first.kind == "SETTER_OUT" and grid_values(first, "pair events scene") == [pair, 0, scene]:
            continue
        if first is None or first.kind != "TERRAIN_IN":
            raise ValueError(f"line {record.line}: missing initial parent call")
        remove = grid_capture_event(stream, first, pair, 0, owner, scene, mesh, parent)
        insert = grid_capture_event(stream, required(stream, "TERRAIN_IN", pair=pair, event=1),
                                    pair, 1, owner, scene, mesh, parent)
        test_end = required(stream, "SETTER_OUT", pair=pair, events=2, scene=scene)
        if remove[1] != insert[1] or remove[3] != insert[2] or remove[5] != insert[4]:
            raise ValueError(f"line {test_end.line}: cell state discontinuity within the same setter")
        if record.words(owner + 0x2E4, 16) != insert[0][30:46]:
            raise ValueError(f"line {test_end.line}: parent does not see the published matrix")
        pairs.append((remove, insert))
    else:
        raise ValueError("missing landscape grid completion marker")
    if next(stream, None) is not None:
        raise ValueError("unexpected records after completion")
    return pairs


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("capture", type=Path)
    cli.add_argument("packet", type=Path)
    cli.add_argument("--grid-replay", action="store_true", help="export live descriptors and touched cells")
    args = cli.parse_args()
    try:
        if args.capture.resolve() == args.packet.resolve() or (args.packet.exists() and args.capture.samefile(args.packet)):
            raise ValueError("packet must differ from capture")
        raw = args.capture.read_bytes()
        encoding = "utf-16" if raw.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig"
        text = raw.decode(encoding, errors="replace")
        if args.grid_replay:
            pairs = extract_grid(text)
            with args.packet.open("w", encoding="ascii", newline="\n") as out:
                print("# event pair kind header grid desc_before desc_after data_before data_after", file=out)
                for pair, events in enumerate(pairs):
                    for kind, columns in enumerate(events):
                        encoded = [struct.pack(f"<{len(words)}I", *words).hex() for words in columns]
                        print("event", pair, kind, *encoded, sep="\t", file=out)
        else:
            words = extract(text)
            args.packet.write_text(" ".join(f"{word:08x}" for word in words) + "\n", encoding="ascii")
    except (KeyError, OSError, ValueError, struct.error) as error:
        cli.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
