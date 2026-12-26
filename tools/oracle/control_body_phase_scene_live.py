"""Export a paired Control+0x59a0 and AniMesh+0x1fb0 capture for replay."""

import argparse
from collections import Counter
from pathlib import Path
import re
import struct

from animesh_pose_pivot_live import Record


MARKER = re.compile(r"(?<!\S)PHASE_SCENE_([A-Z_]+) ([^\r\n]*)")
FIELDS = {
    "IMAGES": "control animesh ngi32",
    "BIND": "owner scene mesh tid",
    "IN": "seq owner scene mesh tid sp caller clock cell mxcsr",
    "NODE": "seq stage node flags valid",
    "DEVICE": "seq stage link device enabled blocked",
    "DEVICE_FIELDS": "seq stage selector flags divisor rate phase",
    "PIVOT_IN": "seq selector out alpha weight author model cell mxcsr",
    "MODEL": "seq row_ptr frame_map keys frames",
    "PIVOT_OUT": "seq out cell mxcsr",
    "SET_IN": "seq scene input caller cell mxcsr",
    "STATE": "seq stage parent joint provider iface children child_count listeners",
    "QUERY": "seq scene parent joint provider caller matrix cell mxcsr",
    "COPY": "seq copy mesh stored_scene kind sender",
    "SET_OUT": "seq scene copies cell mxcsr",
    "OUT": "seq owner scene mesh sp caller cell mxcsr",
    "DONE": "count outstanding",
}
COLUMNS = (
    "id phase mesh mesh_pivot nodes_before nodes_pivot nodes_after pivot "
    "state_in pivot_in pivot_out set_in set_out phase_out request scene_in scene_out "
    "device_in device_mid device_out query copy"
)
DECIMAL = {"seq", "stage", "node", "count", "outstanding", "copy", "copies", "kind"}


def records(text):
    current = None
    for line, raw in enumerate(text.splitlines(), 1):
        marker = MARKER.search(raw)
        if marker is None:
            if current is not None:
                current.body(raw)
            continue
        if current is not None:
            yield current
        kind, suffix = marker.groups()
        if kind not in FIELDS:
            raise ValueError(f"line {line}: unexpected marker {kind}")
        current = Record(kind, line)
        tokens = suffix.removesuffix("quit:").strip().split()
        for token in tokens:
            name, value = token.split("=", 1)
            if name in current.fields:
                raise ValueError(f"line {line}: duplicate field {name}")
            if name == "listeners":
                current.fields[name] = [int(word, 16) for word in value.split(",")]
                continue
            base = 10 if name in DECIMAL else 16
            if not re.fullmatch(r"[0-9a-f]{1,8}", value):
                raise ValueError(f"line {line}: malformed {name}")
            current.fields[name] = int(value, base)
        if current.fields.keys() != set(FIELDS[kind].split()):
            raise ValueError(f"line {line}: malformed fields for {kind}")
    if current is not None:
        yield current


def values(record, names):
    return [record.fields[name] for name in names.split()]


def expect(record, condition, label):
    if not condition:
        raise ValueError(f"line {record.line}: {label}")


def arithmetic(marker, registers):
    expect(registers, registers.fpu is not None, "missing x87 state")
    cw, sw, tw = registers.fpu
    expect(registers, cw == 0x007F and tw == 0xFFFF, "unsupported x87 capture")
    return [cw, sw, tw, *values(marker, "mxcsr cell")]


def pack(words, width="I"):
    return struct.pack(f"<{len(words)}{width}", *words).hex()


def next_record(stream, kind, seq=None, stage=None):
    record = next(stream, None)
    if record is None:
        raise ValueError(f"missing {kind}")
    expect(record, record.kind == kind, f"expected {kind}, got {record.kind}")
    if seq is not None:
        expect(record, record.fields["seq"] == seq, "different call sequence")
    if stage is not None:
        expect(record, record.fields["stage"] == stage, "different call stage")
    return record


def nodes(stream, seq, stage):
    result = []
    for index in range(33):
        node = next_record(stream, "NODE", seq, stage)
        ordinal, flags, valid = values(node, "node flags valid")
        expect(node, ordinal == index and flags <= 0xFF and valid <= 0xFF, "invalid node pair")
        result.append(flags | (valid << 8))
    return result, node


def device(stream, seq, stage):
    gate = next_record(stream, "DEVICE", seq, stage)
    link, address, active, blocked = values(gate, "link device enabled blocked")
    expect(gate, active <= 0xFF and blocked <= 0xFF, "invalid phase gate")
    if link == 0 or address == 0:
        return [link, address, active, blocked, 0, 0, 0, 0, 0], gate
    fields = next_record(stream, "DEVICE_FIELDS", seq, stage)
    return [link, address, active, blocked, *values(fields, "selector flags divisor rate phase")], fields


def read_scene(record, address, mesh):
    child_ptr, count = values(record, "children child_count")
    listeners = record.fields["listeners"]
    expect(record, len(listeners) == 3 and count <= 32 and (count == 0 or child_ptr != 0),
           "invalid child or listener capture")
    return [*values(record, "parent joint provider iface children child_count"), *listeners,
            *record.words(address + 0x7B8, 1), *record.words(address + 0x6F8, 48),
            *record.words(mesh + 0x164, 16), *record.words(mesh + 0x1FC, 1),
            *record.words(child_ptr, count)]


def read_model(capture, root):
    row = capture.words(capture.fields["row_ptr"], 4, 2)
    frame_count = capture.fields["frames"]
    map_start, last_key = row[2:]
    expect(capture, root == 0 and last_key < 0x400 and 0 < frame_count <= 0x800,
           "root author is outside the captured table")
    mapping = []
    if map_start != 0xFFFF:
        expect(capture, map_start == 0, "capture is missing an earlier map slice")
        mapping = capture.words(capture.fields["frame_map"], frame_count, 2)
        expect(capture, max(mapping) <= last_key, "frame map points outside the captured keys")
    keys = capture.words(capture.fields["keys"], (last_key + 1) * 6)
    return ["model", f"{root:08x}", f"{frame_count:08x}", pack(row, "H"), pack(mapping, "H"), pack(keys)]


def read_case(stream, entry, binding, seq):
    expect(entry, entry.fields["seq"] == seq, "nonconsecutive call sequence")
    owner, scene, mesh, tid = values(entry, "owner scene mesh tid")
    expect(entry, [owner, scene, mesh, tid] == binding, "different bound owner, scene, mesh or thread")
    caller, clock = values(entry, "caller clock")
    times = entry.words(owner + 0xD0, 11)
    source_clock = {0x5392: times[3], 0xC73C: times[5]}
    if caller in source_clock:
        expect(entry, clock == source_clock[caller], "argument does not match its caller's clock")
    flags, = entry.words(owner + 0x104, 1)
    expect(entry, flags & 0x10000 == 0, "unexpected pivot-free owner")
    phase = [times[2], times[3], *times[8:11], flags, *entry.words(owner + 0x1EC, 2),
             *entry.words(owner + 0x168, 3), *entry.words(owner + 0x184, 3),
             *entry.words(owner + 0x330, 6), *entry.words(owner + 0x20C, 4),
             *entry.words(owner + 0x234, 8), *entry.words(owner + 0x264, 48)]
    scale = entry.words(mesh + 0x154, 4)
    scale[0] &= 0xFF
    mesh_before = entry.words(mesh + 0x1E4, 7)
    mesh_before[-1] &= 0xFF
    before_nodes, _ = nodes(stream, seq, 1)
    device_in, entry_fp = device(stream, seq, 1)
    pivot = next_record(stream, "PIVOT_IN", seq)
    expect(pivot, values(pivot, "selector author") == [0, 0], "unexpected root pivot query")
    model = None
    if seq == 0:
        model_record = next_record(stream, "MODEL", seq)
        model = read_model(model_record, pivot.fields["author"])
    else:
        model_record = pivot
    mesh_pivot = model_record.words(mesh + 0x1E4, 7)
    mesh_pivot[-1] &= 0xFF
    pivot_nodes, pivot_fp = nodes(stream, seq, 2)
    pivot_out = next_record(stream, "PIVOT_OUT", seq)
    expect(pivot_out, pivot_out.fields["out"] == pivot.fields["out"], "pivot output identity differs")

    setter = next_record(stream, "SET_IN", seq)
    expect(setter, values(setter, "scene input caller") == [scene, owner + 0x2E4, 0x5A88],
           "setter does not receive the owner's matrix")
    request = setter.words(owner + 0x2E4, 16)
    setter_in = next_record(stream, "STATE", seq, 4)
    scene_in = read_scene(setter_in, scene, mesh)
    following = next(stream, None)
    query = copy = None
    if following is not None and following.kind == "QUERY":
        parent, joint, provider = scene_in[:3]
        expect(following, values(following, "seq scene parent joint provider caller") ==
               [seq, scene, parent, joint, provider, 0x2174 if joint == 0xFFFFFFFF else 0x2243],
               "unexpected provider return")
        query = [parent, joint, provider, *arithmetic(following, following),
                 *following.words(following.fields["matrix"], 16)]
        following = next(stream, None)
    if following is not None and following.kind == "COPY":
        expect(following, values(following, "seq copy mesh stored_scene") == [seq, 1, mesh, scene] and
               following.fields["kind"] in (5, 9), "unexpected mesh publication")
        copy = [*values(following, "kind sender mesh stored_scene"), *following.words(scene + 0x778, 16),
                *following.words(mesh + 0x164, 16), *following.words(mesh + 0x1FC, 1)]
        following = next(stream, None)
    if following is None:
        raise ValueError("missing setter return")
    expect(following, following.kind == "SET_OUT" and values(following, "seq scene copies") ==
           [seq, scene, int(copy is not None)], "unexpected setter return")
    setter_out = next_record(stream, "STATE", seq, 5)
    scene_out = read_scene(setter_out, scene, mesh)
    equality = bool((scene_in[9] >> 16) & 0xFF) and scene_in[42:58] == request
    expect(setter_out, not equality or (scene_in == scene_out and not query and not copy),
           "unchanged setter input has side effects")
    device_mid, _ = device(stream, seq, 5)
    endpoint = next_record(stream, "OUT", seq)
    expect(endpoint, values(endpoint, "owner scene mesh sp caller") == [owner, scene, mesh, entry.fields["sp"], caller],
           "owner or call frame changed before return")
    expect(endpoint, endpoint.words(owner + 0x2E4, 16) == request and scene_out[42:58] == request,
           "owner and scene published different words")
    nodes_after, _ = nodes(stream, seq, 5)
    device_out, endpoint_fp = device(stream, seq, 5)
    columns = [
        [owner, scene, mesh, caller, clock], phase, [*scale, *mesh_before], mesh_pivot,
        before_nodes, pivot_nodes, nodes_after,
        [*values(pivot, "selector alpha weight"), *pivot_out.words(pivot.fields["out"], 3)],
        arithmetic(entry, entry_fp), arithmetic(pivot, pivot_fp),
        arithmetic(pivot_out, pivot_out), arithmetic(setter, setter_in), arithmetic(following, setter_out),
        arithmetic(endpoint, endpoint_fp), request, scene_in, scene_out, device_in, device_mid, device_out, query, copy,
    ]
    assert len(columns) == len(COLUMNS.split())
    row = ["case", str(seq), *(pack(words) if words is not None else "-" for words in columns)]
    coverage = "equal" if equality else "queried" if query is not None else "missing_provider"
    return model, row, coverage, pivot.fields["model"]


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("capture", type=Path)
    ap.add_argument("output", type=Path)
    args = ap.parse_args()
    try:
        if args.capture.resolve() == args.output.resolve() or (args.output.exists() and args.capture.samefile(args.output)):
            raise ValueError("output must differ from input")
        source = args.capture.read_bytes()
        encoding = "utf-16" if source.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig"
        stream = iter(records(source.decode(encoding, errors="replace")))
        image = next_record(stream, "IMAGES")
        while (header := next(stream, None)) is not None and header.kind == "IMAGES":
            image = header
        expect(image, all(image.fields.values()), "unresolved module bases")
        if header is None:
            raise ValueError("missing owner binding")
        expect(header, header.kind == "BIND", "expected owner binding")
        binding = values(header, "owner scene mesh tid")
        expect(header, all(binding), "incomplete owner binding")
        model_header = model_id = None
        rows, coverage = [], Counter()
        for entry in stream:
            if entry.kind == "DONE":
                expect(entry, values(entry, "count outstanding") == [len(rows), 0] and bool(rows), "incomplete capture")
                break
            expect(entry, entry.kind == "IN", "expected 59a0 entry")
            model, row, boundary, identity = read_case(stream, entry, binding, len(rows))
            if model is not None:
                model_header, model_id = model, identity
            expect(entry, identity == model_id, "pivot model changed within capture")
            rows.append(row)
            coverage[boundary] += 1
        else:
            raise ValueError("missing completion marker")
        if next(stream, None) is not None:
            raise ValueError("extra records after completion")
        with args.output.open("w", encoding="ascii", newline="\n") as out:
            print("# model author frame_count row map keys", file=out)
            print(f"# case seq {COLUMNS}", file=out)
            print("\t".join(model_header), file=out)
            for row in rows:
                print("\t".join(row), file=out)
        print(f"exported {len(rows)} for {binding[0]:08x}: {dict(coverage)}")
    except (KeyError, OSError, ValueError, struct.error) as error:
        ap.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
