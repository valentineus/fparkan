"""Convert a complete Control+5370 CDB capture into a staged Rust replay."""

import argparse
import re
import struct
from pathlib import Path

from animesh_pose_pivot_live import Record
from control_body_solvers_live import CSR, FP, words

STEPS = ("IN", "ROT_IN", "VEL_IN", "PROVIDER", "VEL_OUT", "MOVE_IN", "OUT")
HEADER = re.compile(
    r"BODY_5370_(" + "|".join(STEPS) + r") seq=(\d+) tid=([\da-f]+) "
    r"owner=([\da-f]{8}) sp=([\da-f]{8})\b([^\r\n]*)"
)
DONE = re.compile(r"CAM_CAPTURE_DONE body_steps=(\d+) ordinary=(\d+) early=(\d+) outstanding=(\d+)")
INVALID = re.compile(r"BODY_5370_INVALID seq=\d+ ([^\r\n]+)")
MODULE = re.compile(r"^([\da-f]{8}) [\da-f]{8}\s+(Control|Ngi32)\s+\(", re.I | re.M)
FAST_RVAS = {"matrix": 0x1C540, "quaternion": 0x17D70, "local": 0x240A0, "inverse": 0x1CA00}
FIELD = re.compile(r"([\w-]+)=([\da-f]+)")


def fields(text):
    result = {}
    for token in text.split():
        pair = FIELD.fullmatch(token)
        if not pair or pair[1] in result:
            raise ValueError(f"invalid or duplicate capture field {token}")
        result[pair[1]] = int(pair[2], 16)
    return result


def optional_row(chunk, label, seq):
    results = re.findall(rf"BODY_5370_{label} seq=(\d+) ([^\r\n]+)", chunk)
    if not results:
        return None
    if len(results) != 1 or results[0][0] != seq:
        raise ValueError(f"invalid or duplicate {label} record for step {seq}")
    return fields(results[0][1])


def fp_state(chunk):
    env, csr = FP.findall(chunk), CSR.findall(chunk)
    if len(env) != 1 or len(csr) != 1:
        raise ValueError(f"invalid floating-point boundary, FP={len(env)}, MXCSR={len(csr)}")
    control, status, tags = (int(v, 16) for v in env[0])
    if tags != 0xFFFF:
        raise ValueError(f"nonempty stack {tags:04x} has no exact register bytes in rF output")
    return dict(control=control, status=status, tags=tags, mxcsr=int(csr[0], 16))


def captured_model(chunk, seq):
    model = optional_row(chunk, "MODEL", seq)
    if model is None:
        return None
    record = Record("MODEL", 0)
    for line in chunk.splitlines():
        record.body(line)
    author = record.words(model["author"], 4, 2)
    start, last = author[2:]
    if last >= 0x400 or (start != 0xFFFF and model["frames"] > 0x800):
        raise ValueError("pose model dump exceeds its capture bounds")
    model["author_words"] = author
    model["frame_map"] = [] if start == 0xFFFF else record.words(
        model["map"] + 2 * start, model["frames"], 2)
    model["key_words"] = record.words(model["keys"], (last + 1) * 6)
    return model


def parse_stage(match, chunk, modules, entry):
    name, seq = match.group(1, 2)
    owner = int(match[4], 16)
    stage = fields(match[6])
    stage["fp"] = fp_state(chunk)
    if name in ("IN", "ROT_IN", "VEL_IN", "VEL_OUT", "OUT"):
        stage["body"] = words(chunk, owner + 0x1B4, 109)
    if name in ("IN", "ROT_IN", "OUT"):
        stage["clocks"] = words(chunk, owner + 0xD0, 12)
        stage["rng"] = words(chunk, modules["control"] + 0x42230, 3)
    if name in ("IN", "ROT_IN"):
        stage["commands"] = words(chunk, owner + 0x100, 40)
    if name == "IN":
        stage["device_info"] = optional_row(chunk, "DEVICE", seq)
        stage["model"] = captured_model(chunk, seq)
    if mesh := optional_row(chunk, "MESH", seq):
        pointer = (entry or stage)["mesh"]
        stage["mesh_phase"] = words(chunk, pointer + 0x1E4, 7)
        stage["mesh_phase"][6] &= 0xFF
        if name == "IN":
            stage["mesh_scale"] = words(chunk, pointer + 0x154, 4)
            stage["mesh_decode"] = mesh["decode"]
    if scene := optional_row(chunk, "SCENE", seq):
        if scene["selector"] != 2:
            raise ValueError(f"unexpected scene selector at step {seq}")
        pointer = (entry or stage)["scene"]
        stage["scene_published"] = words(chunk, pointer + 0x778, 16)
        match = re.search(rf"^{pointer + 0x7BA:08x}[ \t]+([\da-f]{{2}})\b", chunk, re.M)
        if not match:
            raise ValueError(f"missing scene cache byte at {pointer + 0x7BA:08x}")
        stage["scene_dirty"] = int(match[1], 16)
    if name == "ROT_IN":
        stage["base_profile"] = words(chunk, stage["base"], 27)
        stage["active_profile"] = words(chunk, stage["active"], 27)
        stage["phase_device"] = optional_row(chunk, "PHASE_DEVICE", seq)
        stage["fast"] = optional_row(chunk, "FAST", seq)
        if stage["fast"] is None or set(stage["fast"]) != set(FAST_RVAS):
            raise ValueError(f"missing or invalid FastProc fields at step {seq}")
        for operation, rva in FAST_RVAS.items():
            selected = stage["fast"][operation]
            if selected != modules["ngi32"] + rva:
                raise ValueError(f"FastProc {operation} at step {seq} is {selected:08x}, "
                                 f"expected Ngi32+{rva:05x}")
    if name == "MOVE_IN":
        stage["direction"] = words(chunk, stage["vector"], 3)
        stage["cached_velocity"] = words(chunk, owner + 0x200, 3)
        stage["current"] = words(chunk, owner + 0x264, 16)
    return stage


def read_rows(source):
    raw = source.read_bytes()
    log = raw.decode("utf-16" if raw.startswith((b"\xff\xfe", b"\xfe\xff")) else "ascii",
                     errors="replace")
    if INVALID.search(log):
        raise ValueError(INVALID.search(log)[0])
    counts = DONE.findall(log)
    if len(counts) != 1 or counts[0][3] != "0":
        raise ValueError("capture must end with one complete termination marker")
    total, ordinary, early, _ = map(int, counts[0])
    if ordinary == 0 or total != ordinary + early:
        raise ValueError("invalid completion counts")
    events = list(HEADER.finditer(log))
    if not events:
        raise ValueError("capture has no body step entries")
    stop = DONE.search(log).start()
    initial = log[:events[0].start()]
    if MODULE.search(log[events[0].start():stop]):
        raise ValueError("module mapping changed inside the captured body steps")
    modules = {name.lower(): int(base, 16) for base, name in MODULE.findall(initial)}
    armed = re.findall(r"OFFSET_IMAGE base=([\da-f]{8})", initial)
    if ("control" not in modules or "ngi32" not in modules or not armed
            or int(armed[-1], 16) != modules["control"]):
        raise ValueError("missing Ngi32 mapping or inconsistent armed Control image")
    rows = []
    for i, event in enumerate(events):
        kind, seq, tid, owner, sp = event.group(1, 2, 3, 4, 5)
        seq = int(seq)
        identity = dict(tid=tid, owner=owner, sp=sp)
        chunk = log[event.end():events[i + 1].start() if i + 1 < len(events) else len(log)]
        if kind == "IN":
            if seq != len(rows) or (rows and "OUT" not in rows[-1]["stages"]):
                raise ValueError(f"misordered entry at row {seq}")
            rows.append(dict(seq=seq, identity=identity, stages={}))
        if not rows or seq != rows[-1]["seq"] or identity != rows[-1]["identity"]:
            raise ValueError(f"{kind} has no matching call at row {seq}")
        stages = rows[-1]["stages"]
        if kind in stages:
            raise ValueError(f"duplicate {kind} at row {seq}")
        stages[kind] = parse_stage(event, chunk, modules, stages.get("IN"))
    if len(rows) != total:
        raise ValueError("termination count does not match the records")
    seen_early = 0
    for row in rows:
        stage = row["stages"]
        want = list(STEPS)
        if stage["IN"]["mode"] == 6:
            want = ["IN", "OUT"]
            seen_early += 1
        elif stage["ROT_IN"]["active_profile"][21] != 3:
            want.remove("PROVIDER")
        if list(stage) != want:
            raise ValueError(f"invalid stage order at row {row['seq']}: {list(stage)}")
        if stage["IN"]["e4"] != stage["OUT"]["e4"]:
            raise ValueError(f"owner clock changed during row {row['seq']}")
        if "MOVE_IN" in stage:
            if len({stage[key]["dt"] for key in ("ROT_IN", "VEL_IN", "MOVE_IN")}) != 1:
                raise ValueError(f"different time argument at row {row['seq']}")
            expected_rva = 0x5914 if stage["ROT_IN"]["commands"][1] & 0x10000 else 0x5988
            if stage["MOVE_IN"]["call"] != expected_rva:
                raise ValueError(f"unexpected displacement call at row {row['seq']}")
    if seen_early != early:
        raise ValueError("early return count does not match the records")
    return rows


def pack_words(values):
    return struct.pack(f"<{len(values)}I", *values)


def observed_fp(event):
    return [event["fp"][key] for key in ("control", "status", "tags", "mxcsr")] + [event["cell"]]


def physical_clocks(event):
    return [event["clocks"][i] for i in (2, 3, 8, 9, 10)]  # D8, DC, F0, F4, F8


def pack_input(row):
    stages = row["stages"]
    entry, rotation = (stages[name] for name in ("IN", "ROT_IN"))
    raw_owner = bytearray(0x670)
    for offset, values in ((0xD0, entry["clocks"]), (0x100, entry["commands"]),
                           (0x1B4, entry["body"])):
        raw_owner[offset:offset + 4 * len(values)] = pack_words(values)
    for offset, key in ((0x1C, "scene"), (0x20, "mesh"), (0x38, "link"),
                        (0x44, "contact"), (0x5C8, "device")):
        struct.pack_into("<I", raw_owner, offset, entry[key])
    struct.pack_into("<I", raw_owner, 0x50, 4)  # Owner class selected at the entry breakpoint.
    raw_owner[0x618] = entry["flag618"]
    raw_owner[0x65C] = entry["flag65c"]
    device = entry["device_info"]
    tail = [device[key] for key in ("selector", "flags", "divisor", "phase", "rate")] if device else [0] * 5
    provider = stages.get("PROVIDER")
    owner = int(row["identity"]["owner"], 16)
    sp = int(row["identity"]["sp"], 16)
    alignment = (owner & 15) | ((((sp - 0xD4) & 15) == 0) << 16)
    return bytes(raw_owner) + pack_words([
        *rotation["base_profile"], *rotation["active_profile"], *entry["rng"], *observed_fp(entry),
        int(device is not None), *tail, int(provider is not None), provider["scalar"] if provider else 0,
        alignment,
    ])


def pack_model(entry):
    model = entry["model"]
    if not model or model["row"] != 0 or entry["mesh_decode"] != 0x38000100:
        raise ValueError("replay requires the captured row-zero mesh source and decoder")
    _, _, start, last = model["author_words"]
    remap = model["frame_map"]
    return (pack_words([entry["mesh_decode"], start, last, model["frames"], len(remap),
                        *entry["mesh_scale"], *entry["mesh_phase"], entry["scene_dirty"]])
            + struct.pack(f"<{len(remap)}H", *remap) + pack_words(model["key_words"]))


def replay_columns(row):
    events = row["stages"]
    if "ROT_IN" not in events:
        raise ValueError("a six-boundary replay requires ordinary body substeps")
    entry, rotation, velocity_in, velocity_out, move, leave = (
        events[key] for key in ("IN", "ROT_IN", "VEL_IN", "VEL_OUT", "MOVE_IN", "OUT"))
    device = rotation["phase_device"]
    if bool(entry["device_info"]) != bool(device):
        raise ValueError("phase device was not recorded before and after 59a0")
    device_out = [device["phase"], device["rate"]] if device else [0, 0]
    if leave["scene_published"] != leave["body"][0x130 // 4:0x170 // 4]:
        raise ValueError("scene selector 2 transform differs from T2e4")
    label = f"{row['seq']}:{entry['e4']:08x}:{entry['dc']:08x}:{leave['dc']:08x}"
    return (label, pack_input(row), pack_model(entry),
            pack_words([rotation["dt"], rotation["bypass"], *observed_fp(rotation), *rotation["rng"],
                        *physical_clocks(rotation), *rotation["body"], *device_out]),
            pack_words([velocity_in["dt"], velocity_in["bypass"], *observed_fp(velocity_in),
                        *velocity_in["body"]]),
            pack_words([*observed_fp(velocity_out), *velocity_out["body"], *velocity_out["mesh_phase"]]),
            pack_words([move["dt"], move["call"], *observed_fp(move), *move["direction"],
                        *move["cached_velocity"], *move["current"], *move["mesh_phase"]]),
            pack_words([*observed_fp(leave), *leave["rng"], *physical_clocks(leave), *leave["body"],
                        *leave["scene_published"], *leave["mesh_phase"], leave["scene_dirty"]]))


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("capture", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    try:
        if (args.capture.resolve() == args.output.resolve()
                or (args.output.exists() and args.capture.samefile(args.output))):
            cli.error("capture and export must differ")
        rows = [replay_columns(row) for row in read_rows(args.capture)]
        with args.output.open("w", encoding="ascii", newline="\n") as output:
            output.write("# seq:E4:incoming-DC:outgoing-DC, input, model, rotation-in, "
                         "velocity-in, velocity-out, displacement-in, return\n")
            for label, *columns in rows:
                output.write("\t".join([label, *(value.hex() for value in columns)]) + "\n")
    except (OSError, ValueError, KeyError, struct.error) as error:
        cli.error(str(error))
    print(f"serialized {len(rows)} complete Control+5370 calls")


if __name__ == "__main__":
    main()
