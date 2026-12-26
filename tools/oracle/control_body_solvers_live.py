"""Convert a BodySolvers capture to a Control+153c0 or Control+14780 replay."""

import argparse
import re
import struct
from pathlib import Path


HEADER = re.compile(
    r"BODY_SOLVER_(ROT_IN|VEL_IN|VEL_OUT) seq=(\d+) tid=([\da-f]+) "
    r"owner=([\da-f]{8}) sp=([\da-f]{8})\b([^\r\n]*)"
)
WORD_ROW = re.compile(r"^([\da-f]{8})((?:[ \t]+[\da-f]{8}){1,4})[ \t\r]*$", re.M)
PAIR = re.compile(r"(\w+)=([\da-f]+)\b")
FP = re.compile(r"fpcw=([\dA-F]+):[^\r\n]*?fpsw=([\dA-F]+):[^\r\n]*?fptw=([\dA-F]+)")
CSR = re.compile(r"mxcsr=([\da-f]{8})")
DONE = re.compile(r"CAM_CAPTURE_DONE solvers=(\d+) mode3=(\d+) outstanding=(\d+)")


def numbers(source):
    return {name: int(word, 16) for name, word in PAIR.findall(source)}


def words(stage, address, count):
    memory = {}
    for match in WORD_ROW.finditer(stage):
        start = int(match[1], 16)
        for i, word in enumerate(match[2].split()):
            location = start + 4 * i
            if location in memory:
                raise ValueError(f"duplicate word at {location:08x}")
            memory[location] = int(word, 16)
    try:
        return [memory[address + i * 4] for i in range(count)]
    except KeyError as e:
        raise ValueError(f"missing dump word at {e.args[0]:08x}") from e


def snapshot(header, chunk, address, commands):
    fp = FP.findall(chunk)
    csr = CSR.findall(chunk)
    if len(fp) != 1 or len(csr) != 1:
        raise ValueError(f"expected one captured FP environment at {header[1:3]}")
    control, status, tag = (int(w, 16) for w in fp[0])
    if tag != 0xFFFF:
        raise ValueError("capture does not contain raw active x87 register bytes")
    return {
        "header": numbers(header[6]),
        "state": words(chunk, address, 109),
        "commands": words(chunk, commands, 9),
        "control": control,
        "status": status,
        "tags": tag,
        "mxcsr": int(csr[0], 16),
    }


def parse(path):
    raw = path.read_bytes()
    log = raw.decode("utf-16" if raw.startswith((b"\xff\xfe", b"\xfe\xff")) else "ascii",
                     errors="replace")
    matches = list(HEADER.finditer(log))
    marker = DONE.findall(log)
    if len(marker) != 1 or not matches or marker[0][2] != "0" or len(matches) != 3 * int(marker[0][0]):
        raise ValueError("capture did not produce all three stages for each reported call")
    if marker[0][1] != "0":
        raise ValueError("live profile mode 3 has a separate provider snapshot")
    ngi = re.findall(r"^([\da-f]{8}) [\da-f]{8}\s+Ngi32\s+\(", log, re.I | re.M)
    if not ngi:
        raise ValueError("missing Ngi32 module mapping")
    ngi = int(ngi[-1], 16)
    rows = []
    for i in range(0, len(matches), 3):
        events = matches[i:i + 3]
        if [m[1] for m in events] != ["ROT_IN", "VEL_IN", "VEL_OUT"]:
            raise ValueError("unexpected capture order")
        identity = [m.group(2, 3, 4, 5) for m in events]
        if identity != [identity[0]] * 3 or int(identity[0][0]) != i // 3:
            raise ValueError(f"unexpected capture identity: {identity}")
        owner = int(events[0][4], 16)
        chunks = [
            log[m.end(): matches[i + j + 1].start() if i + j + 1 < len(matches) else len(log)]
            for j, m in enumerate(events)
        ]
        rot_in, vel_in, vel_out = [
            snapshot(m, c, owner + 0x1B4, owner + 0x100) for m, c in zip(events, chunks)
        ]
        h = rot_in["header"]
        if h["this"] != owner + 0x1B4 or h["link"] != owner or h["commands"] != owner + 0x100:
            raise ValueError("invalid captured owner identity")
        if any(s["header"][clock] != h[clock] for s in (vel_in, vel_out) for clock in ("e4", "dc")):
            raise ValueError("clock changed across solver boundaries")
        if any(vel_in["header"][arg] != h[arg] for arg in ("dt", "bypass")):
            raise ValueError("velocity call used different tick arguments")
        if any(s["state"][offset // 4] != h[key] for s in (rot_in, vel_in, vel_out)
               for offset, key in [(4, "link"), (0x1AC, "baseprofile"), (0x1B0, "activeprofile")]):
            raise ValueError("unexpected body pointers across solver boundaries")
        fast = re.search(r"BODY_SOLVER_FAST ([^\r\n]*)", chunks[0])
        link = re.search(r"BODY_SOLVER_LINK ([^\r\n]*)", chunks[0])
        if not fast or not link:
            raise ValueError("missing body context")
        fast = numbers(fast[1])
        if fast["matrix"] - ngi != 0x1C540 or fast["quaternion"] - ngi != 0x17D70:
            raise ValueError("unsupported Ngi32 dispatch")
        rows.append({
            "rot_in": rot_in, "vel_in": vel_in, "vel_out": vel_out,
            "profiles": {
                "base": words(chunks[0], h["baseprofile"], 27),
                "active": words(chunks[0], h["activeprofile"], 27),
            },
            "owner_flags": numbers(link[1]),
            "normalize_cell": fast["cell"],
            "sequence": int(identity[0][0]),
            "caller_sp": int(identity[0][3], 16),
        })
    return rows


def velocity_replay(case):
    before, after = (case[key] for key in ("vel_in", "vel_out"))
    state = before["state"]
    # Body velocity and the temporary prior velocity are the only writes.
    writable = {offset // 4 for offset in (0x14, 0x18, 0x1C, 0x170, 0x174, 0x178)}
    if any(before_word != after_word and i not in writable
           for i, (before_word, after_word) in enumerate(zip(state, after["state"]))):
        raise ValueError("153c0 changed an unexpected body word")
    if (before["commands"] != after["commands"]
            or before["header"]["cell"] != after["header"]["cell"]):
        raise ValueError("153c0 changed the commands or Ngi normalization cell")
    if before["control"] != 0x007F:
        raise ValueError("153c0 replay expects CW=007f")
    request = struct.pack(
        "<74I4B2H",
        *state[0x08 // 4:0x14 // 4],
        *state[0x14 // 4:0x20 // 4],
        *state[0x170 // 4:0x17C // 4],
        *state[0xB0 // 4:0x130 // 4],
        *state[0x194 // 4:0x1A0 // 4],
        *case["profiles"]["active"],
        before["header"]["dt"], 0, before["mxcsr"],
        state[0x1A8 // 4] & 0xFF, (state[0x1A8 // 4] >> 16) & 0xFF,
        case["owner_flags"]["flag618"], before["header"]["bypass"],
        before["status"], before["tags"],
    ) + bytes(80)
    # The live debugger does not export the empty registers' residual bytes.
    expected = struct.pack(
        "<7I3H",
        *after["state"][0x14 // 4:0x20 // 4],
        *after["state"][0x170 // 4:0x17C // 4],
        after["mxcsr"], after["control"], after["status"], after["tags"],
    )
    label = f"{case['sequence']}:{before['header']['e4']:08x}:{before['header']['dc']:08x}"
    return f"{label}\t{request.hex()}\t{expected.hex()}"


def rotation_replay(case):
    before, after = (case[key] for key in ("rot_in", "vel_in"))
    header = before["header"]
    owner = header["this"] - 0x1B4
    owner_alignment = owner & 15
    if owner_alignment & 3:
        raise ValueError("14780 capture has an unaligned owner")
    if before["control"] != 0x007F:
        raise ValueError("14780 replay expects CW=007f")
    if before["commands"] != after["commands"]:
        raise ValueError("14780 changed the commands")
    # The relative matrix is at entry ESP - 0x40. Three arguments and the
    # return address leave its alignment equal to the captured caller SP.
    align_relative_matrix = (case["caller_sp"] & 15) == 0
    bypass = header["bypass"] | (owner_alignment << 8) | (align_relative_matrix << 16)
    request = struct.pack(
        "<179I",
        *before["state"], *before["commands"], *case["profiles"]["base"], *case["profiles"]["active"],
        0x14780, header["dt"], bypass, case["owner_flags"]["flag618"],
        case["owner_flags"]["flag65c"], before["mxcsr"], case["normalize_cell"],
    ) + struct.pack(
        "<5H", before["control"], 0, before["status"], 0, before["tags"],
    ).ljust(108, b"\x00") + bytes(4)
    # Only the initialized input placeholders use zeros for unrecorded x87
    # register bytes and errno. The response projection excludes those fields.
    expected = struct.pack(
        "<120I3H",
        *after["state"], *after["commands"], after["mxcsr"], after["header"]["cell"],
        after["control"], after["status"], after["tags"],
    )
    label = f"{case['sequence']}:{header['e4']:08x}:{header['dc']:08x}"
    return f"{label}\t{request.hex()}\t{expected.hex()}"


def main():
    cli = argparse.ArgumentParser()
    cli.add_argument("capture", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--rotation", action="store_true", help="export 14780 instead of 153c0")
    args = cli.parse_args()
    try:
        if (args.capture.resolve() == args.output.resolve()
                or (args.output.exists() and args.capture.samefile(args.output))):
            cli.error("capture and export must differ")
        project = rotation_replay if args.rotation else velocity_replay
        rows = [project(case) for case in parse(args.capture)]
        args.output.write_text("\n".join(rows) + "\n", encoding="ascii")
    except (OSError, ValueError, KeyError, struct.error) as error:
        cli.error(str(error))
    leaf = "14780" if args.rotation else "153c0"
    print(f"serialized {len(rows)} complete Control+{leaf} calls")


if __name__ == "__main__":
    main()
