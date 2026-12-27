"""Prepare a Control+0x234c0 replay from the camera publication CDB log.

Example:
    python tools/oracle/control_camera_live.py window-native.log \
        --oracle target/oracle/control-camera-evaluation.exe \
        --control "C:/GOG Games/Parkan - Iron Strategy/Control.dll" \
        --output target/oracle/live-camera.tsv

Set FPARKAN_CAMERA_PUBLISH_REPLAY to the output file and run
    cargo test -p fparkan-x87 --lib live_234c0_replays_terrain_publications -- --ignored
"""

import argparse
from pathlib import Path
import re
import struct
import subprocess


STAGES = ("INPUT", "CPT_A", "CPT_B", "NODE_A", "NODE_B", "BASIS", "PUBLISH")
PUBLICATION_ID = ("seq", "tid", "device", "owner", "clock", "mode", "receiver")
STAGE_FIELDS = {
    "INPUT": (*PUBLICATION_ID, "phase", "binding", "cptA", "cptB"),
    "CPT_A": (),
    "CPT_B": (),
    "NODE_A": ("seq", "matrix"),
    "NODE_B": ("seq", "matrix"),
    "BASIS": ("seq", "device", "cell"),
    "PUBLISH": (*PUBLICATION_ID, "selector", "matrix"),
}
SECTION = re.compile(rf"^CAM_({'|'.join(STAGES)})(?=\s|$)")
FIELD = re.compile(r" (\w+)=([0-9a-f,]+)(?=\s|$)")
DUMP = re.compile(r"(?<!\w)([0-9a-f]{8})  +([0-9a-f]{8}(?: +[0-9a-f]{8}){0,3})\s*$")
FP = re.compile(r"^fpcw=([0-9a-f]{4}).*fpsw=([0-9a-f]{4}).*fptw=([0-9a-f]{4})$", re.I)
MXCSR = re.compile(r"^mxcsr=([0-9a-f]{8})$", re.I)


def packets_from_log(path):
    packets = []
    current = {}
    stage = None
    with path.open(encoding="utf-8-sig", errors="strict") as stream:
        for line_number, line in enumerate(stream, 1):
            if line.rstrip() == "CAM_PUBLISH_CAPTURE_DONE":
                if not current:
                    raise ValueError("capture contains no paired publications")
                validate_packet(len(packets), current)
                packets.append(current)
                return packets
            if name := SECTION.match(line):
                key = name[1]
                if key == "INPUT" and current:
                    validate_packet(len(packets), current)
                    packets.append(current)
                    current = {}
                expected = STAGES[len(current)] if len(current) < len(STAGES) else "INPUT or capture end"
                if key != expected:
                    raise ValueError(f"line {line_number}: expected {expected}, got {key}")
                fields = FIELD.findall(line, name.end())
                header = dict(fields)
                if len(fields) != len(header) or set(header) != set(STAGE_FIELDS[key]):
                    raise ValueError(f"line {line_number}: invalid CAM_{key} header")
                stage = {"header": header, "memory": {}}
                current[key] = stage
            if stage is None:
                continue
            if mem := DUMP.search(line):
                address = int(mem[1], 16)
                for index, word in enumerate(mem[2].split()):
                    word_address = address + 4 * index
                    if word_address in stage["memory"]:
                        raise ValueError(f"line {line_number}: repeated memory word {word_address:08x}")
                    stage["memory"][word_address] = int(word, 16)
            if status := FP.match(line):
                if "fp" in stage:
                    raise ValueError(f"line {line_number}: repeated x87 state")
                stage["fp"] = [int(word, 16) for word in status.groups()]
            if mxcsr := MXCSR.match(line):
                if "mxcsr" in stage:
                    raise ValueError(f"line {line_number}: repeated MXCSR")
                stage["mxcsr"] = int(mxcsr[1], 16)
    raise ValueError("capture did not reach CAM_PUBLISH_CAPTURE_DONE")


def validate_packet(sequence, packet):
    if tuple(packet) != STAGES:
        missing = ", ".join(name for name in STAGES if name not in packet)
        raise ValueError(f"publication {sequence}: incomplete or out of order, missing {missing}")
    start = packet["INPUT"]["header"]
    if start["seq"] != str(sequence):
        raise ValueError(f"publication {sequence}: invalid INPUT seq {start['seq']}")
    for key, fields in (
        ("NODE_A", ("seq",)), ("NODE_B", ("seq",)), ("BASIS", ("seq", "device")),
        ("PUBLISH", PUBLICATION_ID),
    ):
        header = packet[key]["header"]
        for field in fields:
            if start[field] != header[field]:
                raise ValueError(f"publication {sequence}: CAM_{key} {field} does not match INPUT")
    if packet["PUBLISH"]["header"]["selector"] != "0":
        raise ValueError(f"publication {sequence}: unexpected Terrain selector")
    for key in ("CPT_B", "BASIS", "PUBLISH"):
        stage = packet[key]
        if "fp" not in stage or "mxcsr" not in stage:
            raise ValueError(f"publication {sequence}: missing CAM_{key} FP state")
        cw, _, tags = stage["fp"]
        if cw != 0x007F or tags != 0xFFFF:
            raise ValueError(f"publication {sequence}: unsupported CAM_{key} x87 stack")


def words(stage, address, count):
    memory = stage["memory"]
    result = []
    for i in range(count):
        word_address = address + 4 * i
        if word_address not in memory:
            raise ValueError(f"missing memory word at {word_address:08x}")
        result.append(memory[word_address])
    return result


def point(stage):
    descriptor = first_address(stage)
    record, _, node = words(stage, descriptor, 3)
    return [node, *words(stage, record + 0x0C, 6)]


def binding_row(sequence, packet):
    """Keep object identity within a capture, and both owner-relative CPT slots."""
    start = packet["INPUT"]["header"]
    fields = [sequence, *(int(start[name], 16) for name in ("owner", "device", "binding"))]
    bases = []
    for suffix in ("A", "B"):
        stage = packet[f"CPT_{suffix}"]
        slot = int(start["cpt" + suffix])
        address = first_address(stage)
        record, component, node = words(stage, address, 3)
        base = address - slot * 12
        if not record or base <= 0:
            raise ValueError("missing CPT record or invalid index")
        bases.append(base)
        fields.extend((slot, component, node, *words(stage, record + 0x0C, 6)))
    if bases[0] != bases[1]:
        raise ValueError("camera points do not share the owner's CPT table")
    return " ".join(f"{value:08x}" for value in fields)


def interface_row(sequence, packet):
    """Preserve the checked device/receiver identity at both capture sites."""
    start = packet["INPUT"]["header"]
    publish = packet["PUBLISH"]["header"]
    return " ".join([
        str(sequence), start["tid"], start["device"], start["owner"],
        start["clock"], start["mode"], start["receiver"],
        publish["receiver"], publish["selector"],
    ])


def matrix(stage):
    address = stage["header"].get("matrix")
    start = int(address, 16) if address else first_address(stage)
    return words(stage, start, 16)


def first_address(stage):
    if not stage["memory"]:
        raise ValueError("missing memory dump")
    return next(iter(stage["memory"]))


def pack(words_):
    return struct.pack(f"<{len(words_)}I", *words_)


def convert(sequence, packet):
    validate_packet(sequence, packet)
    capture, basis, publish = (packet[name] for name in ("INPUT", "BASIS", "PUBLISH"))
    start = capture["header"]
    device, owner = (int(start[name], 16) for name in ("device", "owner"))
    clock, mode = (int(start[name], 16) for name in ("clock", "mode"))
    if mode not in (0x100, 0x200):
        raise ValueError(f"invalid publication mode {mode:x}")
    live_motion = words(capture, device + 0xA0, 14)
    scale = words(capture, owner + 0x53C, 3)
    phase = [int(word, 16) for word in start["phase"].split(",")]
    request = [clock, mode, *phase]
    # CPT B contains the +0x235df state after the enable gate and BC store.
    # The earlier +0x234c0 entry uses fixture SW=0, an enabled receiver and
    # sentinels for the initial length cell and BC. It overwrites BC before use.
    request.extend([1, 1, packet["CPT_B"]["mxcsr"], 0x12345678, 0, 0xFFFF])
    motion = live_motion.copy()
    motion[7:10] = [0x12345670, 0x12345671, 0x12345672]
    request.extend(motion)
    request.extend(scale)
    for name in ("CPT_A", "CPT_B"):
        request.extend(point(packet[name]))
    for name in ("NODE_A", "NODE_B"):
        request.extend(matrix(packet[name]))
    if len(request) != 73:
        raise ValueError(f"invalid request length at row {sequence}")
    published = matrix(publish)
    cell = int(basis["header"]["cell"], 16)
    _, status, tags = publish["fp"]
    observed_fp = [publish["mxcsr"], cell, status, tags]
    return (
        start["device"], start["clock"], pack(request) + bytes(80),
        pack(live_motion), pack(matrix(basis)), pack(published), pack(observed_fp),
        mode, packet["CPT_B"]["fp"][1],
    )


def compare(data, expected, sequence, field):
    if data != expected:
        actual = struct.unpack(f"<{len(data) // 4}I", data)
        wanted = struct.unpack(f"<{len(expected) // 4}I", expected)
        detail = next(
            (f"word {i} {got:08x} != {want:08x}"
             for i, (got, want) in enumerate(zip(actual, wanted)) if got != want),
            "length differs",
        )
        raise ValueError(f"publication {sequence}, {field}: {detail}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path)
    parser.add_argument("--oracle", type=Path, required=True)
    parser.add_argument("--control", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--bindings", type=Path, help="owner/slot inputs for the runtime camera test")
    parser.add_argument("--interfaces", type=Path, help="checked camera interface identities")
    args = parser.parse_args()
    packets = []
    bindings = []
    interfaces = []
    for i, packet in enumerate(packets_from_log(args.trace)):
        try:
            packets.append(convert(i, packet))
            if args.bindings:
                bindings.append(binding_row(i, packet))
            if args.interfaces:
                interfaces.append(interface_row(i, packet))
        except ValueError as err:
            raise ValueError(f"invalid replay inputs at publication {i}: {err}") from err
    response = subprocess.run(
        [args.oracle.resolve(), args.control.resolve()],
        input=b"".join(packet[2] for packet in packets),
        capture_output=True,
        check=True,
    ).stdout
    if len(response) != 340 * len(packets):
        raise ValueError("native oracle returned an unexpected packet count")

    rows = [
        "# seq device clock request native_response captured_motion basis publication captured_fp",
        "# request SW at Control+0x234c0 is synthetic 0000; captured 235df SW is listed per row",
        "# live publication modes: " + ", ".join(f"{mode:03x}" for mode in sorted({p[7] for p in packets})),
    ]
    for i, (device, clock, request, motion, basis, publication, fp, mode, captured_sw) in enumerate(packets):
        native = response[340 * i:340 * (i + 1)]
        compare(native[:56], motion, i, "motion")
        compare(native[196:260], publication, i, "Terrain publication")
        compare(native[180:196], fp, i, "FP and length cell")
        payload = (request, native, motion, basis, publication, fp)
        rows.append(f"# seq={i} captured_mode={mode:03x} captured_235df_sw={captured_sw:04x}")
        rows.append(" ".join([str(i), device, clock, *(data.hex() for data in payload)]))
    args.output.write_text("\n".join(rows) + "\n", encoding="ascii")
    if args.bindings:
        args.bindings.write_text("\n".join(bindings) + "\n", encoding="ascii")
    if args.interfaces:
        args.interfaces.write_text("\n".join(interfaces) + "\n", encoding="ascii")
    print(f"Compared {len(packets)} native publications, saved {args.output}")


if __name__ == "__main__":
    main()
