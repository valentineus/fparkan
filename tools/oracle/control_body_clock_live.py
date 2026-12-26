
"""Convert a complete class-4 startup and first body tick capture to Rust replay."""

import argparse
import re
import struct
from pathlib import Path

from control_body_solvers_live import CSR, FP, words

STAGES = ("INIT_IN", "INIT_OUT", "TICK_IN", "STEP_IN")
HEADER = re.compile(
    r"BODY_CLOCK_(" + "|".join(STAGES) + r") (tid=[0-9a-f]+ owner=[0-9a-f]+[^\r\n]*)"
)
FIELD = re.compile(r"([a-z_0-9]+)=([0-9a-f]+)")
DONE = re.compile(r"(?<!\S)BODY_CLOCK_DONE\r?$", re.M)
WORLD = re.compile(r"INIT_WORLD_IMAGE base=([0-9a-f]{8})")


def fields(text):
    values = {}
    for token in text.split():
        field = FIELD.fullmatch(token)
        if not field or field[1] in values:
            raise ValueError(f"invalid or duplicate clock field {token}")
        values[field[1]] = int(field[2], 10 if field[1] == "commands" else 16)
    return values


def read_capture(path):
    raw = path.read_bytes()
    encoded = "utf-16" if raw.startswith((b"\xff\xfe", b"\xfe\xff")) else "latin-1"
    log = raw.decode(encoded)
    events = list(HEADER.finditer(log))
    markers = list(DONE.finditer(log))
    if [event[1] for event in events] != list(STAGES) or len(markers) != 1:
        raise ValueError("capture needs one complete INIT_IN, INIT_OUT, TICK_IN, STEP_IN")
    if events[-1].end() >= markers[0].start():
        raise ValueError("clock completion marker precedes the first body step")
    mappings = WORLD.findall(log[:events[0].start()])
    if not mappings:
        raise ValueError("missing World3D image base")
    world = int(mappings[-1], 16)
    result = []
    for i, event in enumerate(events):
        end = events[i + 1].start() if i + 1 < len(events) else markers[0].start()
        text = log[event.end():end]
        row = fields(event[2])
        fpu = FP.search(text)
        if not fpu or not CSR.search(text) or int(fpu[1], 16) != 0x007F or int(fpu[3], 16) != 0xFFFF:
            raise ValueError(f"unsupported floating-point snapshot at {event[1]}")
        # Keep the specific three clock rows, since the rest of the dump can
        # contain overlapping body and queue ranges.
        address = row["owner"] + 0xD0
        clock_row = r"(?:[ \t]+[0-9a-f]{8}){4}[ \t]*\r?\n"
        clock_dump = re.search(
            "^" + "".join(f"{address + 16 * row_index:08x}" + clock_row for row_index in range(3)),
            text[:fpu.start()],
            re.M,
        )
        if not clock_dump:
            raise ValueError(f"missing three clock rows at {event[1]}")
        row["clocks"] = words(clock_dump[0], address, 12)
        if event[1] == "INIT_IN":
            row["commands"] = words(text[clock_dump.end():fpu.start()], row["owner"] + 0x370, 1)[0]
        elif event[1] == "TICK_IN":
            row["queue_adjustment"] = words(text[:clock_dump.start()], world + 0x795140, 4)
        result.append(row)
    return world, result


def verify_capture(world, rows):
    initial, ready, tick, step = rows
    for field in ("owner", "scene", "tid"):
        if len({row[field] for row in rows}) != 1:
            raise ValueError(f"clock stages changed {field}")
    if initial["mesh"] != ready["mesh"] or ready["mesh"] != step["mesh"]:
        raise ValueError("clock stages changed mesh")
    if initial["sp"] != ready["sp"]:
        raise ValueError("event4 did not return to its recorded frame")
    if not initial["stamp"]:
        raise ValueError("event4 has a zero bind argument instead of the startup stamp")
    if ready["e0"] != (ready["clocks"][4] & 0xFF):
        raise ValueError("event4 enable byte differs from its memory dump")
    # The trace has no BL sample. The branch at 0x31928 appends one command
    # on initialization. A repeat leaves the recorded queue length unchanged.
    first_attachment = ready["commands"] - initial["commands"]
    if first_attachment not in (0, 1):
        raise ValueError("event4 command queue must stay the same or grow by one")
    caller = initial["world_ret"] - world
    if caller in (0x7E71, 0x80AC, 0x8583, 0xA0FE) and initial["stamp"] != initial["game"]:
        raise ValueError("object startup stamp differs from its World3D call argument")
    if tick["wire"] != tick["game"] or tick["wire"] != tick["clock_lo"]:
        raise ValueError("queue stamp differs from its World3D clock")
    offset, _, paused, _ = tick["queue_adjustment"]
    if tick["winmm_low"] != (tick["clock_lo"] - offset + paused) & 0xFFFF_FFFF:
        raise ValueError("reconstructed WinMM word differs from the queue clock and adjustments")
    if (step["same_tick"] != 1 or step["sp"] + 0x1CC != tick["sp"]
            or step["wire"] != step["game"] or step["wire"] != tick["wire"]
            or step["clock"] != tick["clock"]):
        raise ValueError("first 0x5370 call must be linked to the recorded 0xbcf0 input")
    if step["clock"] != step["clocks"][5]:
        raise ValueError("first physical step did not use the accepted Control E4 clock")
    return first_attachment


def pack(values):
    return struct.pack(f"<{len(values)}I", *values).hex()


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("capture", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    try:
        if (args.capture.resolve() == args.output.resolve()
                or (args.output.exists() and args.capture.samefile(args.output))):
            raise ValueError("capture and output must differ")
        world, rows = read_capture(args.capture)
        first_attachment = verify_capture(world, rows)
        initial, ready, tick, step = rows
        label = f"{initial['owner']:08x}:{initial['mesh']:08x}:{initial['stamp']:08x}"
        # The hardware observer selects owner class 4 before recording INIT_IN.
        bootstrap = pack([
            initial["stamp"], 4, *initial["clocks"], *ready["clocks"],
            ready["clock_arg"], first_attachment,
        ])
        first_tick = pack([
            tick["wire"], tick["clock"], tick["winmm_low"], step["same_tick"],
            *tick["clocks"], *step["clocks"],
        ])
        with args.output.open("w", encoding="ascii", newline="\n") as out:
            out.write("# owner:mesh:stamp, bootstrap, first physical tick\n")
            out.write(f"{label}\t{bootstrap}\t{first_tick}\n")
    except (OSError, ValueError, KeyError, struct.error) as error:
        cli.error(str(error))
    print(f"exported class-4 startup and first physical tick for {label}")


if __name__ == "__main__":
    main()
