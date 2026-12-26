"""Pair a Control +0x9950 call and the earlier AniMesh pose passes in AutoDemo."""

import argparse
from pathlib import Path
import re

from animesh_initial_live import mesh_snapshot, sections
from animesh_node_live import FP, check, number, read, word


def scene(chunk, records, start, mesh, sequence):
    header, memory, nodes, order = mesh_snapshot(records, start - 1, mesh)
    check(len(records) == start + 1 + len(nodes), "extra records after nodes")
    status = [m for s in chunk.splitlines() if (m := FP.fullmatch(s))]
    mxcsr = re.findall(r"^mxcsr=([0-9a-f]{8})$", chunk, re.M)
    check(len(status) == len(mxcsr) == 1, "expected a single processor state")
    cw, sw, tw = (int(value, 16) for value in status[0].groups())
    check(cw == 0x7f and tw == 0xffff, "unexpected x87 control or tags")
    fields = [*read(memory, mesh + 0x154, 20), *read(memory, mesh + 0x1e4, 8)]
    yield ("SCENE", sequence, cw, sw, tw, int(mxcsr[0], 16), *fields)
    yield ("ORDER", *order)
    yield from (("NODE", *row) for row in nodes)
    return (header, memory, nodes)


def setup(chunk, mesh, owner, sequence, pointers):
    records = list(sections(chunk))
    header, table = records[1][0:2]
    check(header == "BINDINGS" and word(table, "owner") == owner, "wrong binding owner")
    binding_base = word(table, "base")
    binding_count = number(table, "count")
    check(binding_count == 18 and binding_base, "unexpected binding table")
    pointers.append(binding_base)
    yield ("BINDINGS", binding_count)
    for i in range(binding_count):
        tag, hdr, data = records[i + 2]
        check(tag == "BINDING" and number(hdr, "ordinal") == i, "unexpected binding ordinal")
        source, *row = read(data, binding_base + 20 * i, 5)
        check(source != 0, "null CTL source")
        pointers.append(source)
        yield ("BIND", *row, *read(data, source, 9))

    first = 2 + binding_count
    tag, table, _ = records[first]
    check(tag == "DEVICES" and word(table, "base"), "missing physical table")
    count = number(table, "count")
    check(count == 13, "unexpected physical prefix")
    pointers.append(word(table, "base"))
    yield ("DEVICES", count)
    for i in range(count):
        tag, hdr, data = records[first + 1 + i]
        check(tag == "DEVICE" and number(hdr, "ordinal") == i, "unexpected device ordinal")
        address = word(hdr, "ptr")
        device = read(data, address + 0xc, 14)
        check(device[12:] == [owner, mesh], "wrong device owner or mesh")
        tracks, length, capacity, binding_owner = device[4:8]
        check(length <= capacity and (not length or tracks), "invalid track range")
        check(binding_owner == owner + 0x5a0, "wrong device binding owner")
        pointers.extend([address, *device])
        values = read(data, tracks, length * 5)
        # +0x10 is a byte. Its following three padding bytes are untouched.
        pointers.extend(value & 0xffffff00 for value in values[4::5])
        yield ("DEVICE", length, *values)

    header, memory, nodes = yield from scene(chunk, records, first + 1 + count, mesh, sequence)
    pointers.extend([word(header, "scene"), *read(memory, mesh + 0x1a8, 15)])
    for row in nodes:
        pointers.extend(row[:5] + row[6:0x100 // 4] + row[0x11c // 4:])
    pointers.extend(read(memory, mesh + 0x154, 20))
    pointers.extend(read(memory, mesh + 0x1e4, 6))


def extract(text):
    done = re.findall(r"^INIT_CAPTURE_DONE mesh=([0-9a-f]+) owner=([0-9a-f]+) ", text, re.M)
    check(len(done) == 1, "expected one completed owner capture")
    mesh, owner = (int(value, 16) for value in done[0])
    images = {}
    for module in ("MESH", "CONTROL"):
        bases = re.findall(rf"^INIT_{module}_IMAGE .*base=([0-9a-f]+)$", text, re.M)
        check(bases, f"missing {module} base")
        images[module] = int(bases[-1], 16)
    starts = list(re.finditer(r"^(?:INIT_8B30_IN|INIT_9950_IN|INIT_9950_OUT|BODY_CLOCK_INIT_IN) ", text, re.M))
    check(len(starts) == 7, "expected four prepasses, two setup boundaries and body clock")
    chunks = [text[a.start():b.start()] for a, b in zip(starts, starts[1:])]
    output = []
    stable = [[], []]
    for i, chunk in enumerate(chunks):
        tag, fields, _ = next(sections(chunk))
        check(word(fields, "mesh") == mesh, "unexpected mesh")
        if i < 4:
            check(tag == "8B30_IN" and number(fields, "index") == i, "unexpected prepass order")
            check(word(fields, "caller") == images["MESH"] + (0x951e if i == 0 else 0x534e),
                  "unexpected pose caller")
            output.extend(scene(chunk, list(sections(chunk)), 1, mesh, i))
        else:
            check(word(fields, "owner") == owner, "wrong setup owner")
            if i == 4:
                check(tag == "9950_IN" and word(fields, "caller") == images["CONTROL"] + 0x9041,
                      "unexpected setup caller")
            else:
                check(tag == "9950_OUT", "missing setup return")
            output.extend(setup(chunk, mesh, owner, i, stable[i - 4]))
    check(stable[0] == stable[1], "pointers, device header, padding or fixed mesh fields changed")
    output.append(("SETUP_EAX", word(fields, "eax")))
    return output


def check_corrupt(text):
    for pattern, replacement, complaint in (
        (r"^INIT_9950_OUT owner=[0-9a-f]+", "INIT_9950_OUT owner=00000000", "wrong setup owner"),
        (r"^INIT_DEVICE ordinal=1 ", "INIT_DEVICE ordinal=0 ", "unexpected device ordinal"),
        (r"^INIT_BINDING ordinal=2$", "INIT_BINDING ordinal=3", "unexpected binding ordinal"),
    ):
        altered, n = re.subn(pattern, replacement, text, count=1, flags=re.M)
        check(n == 1, "missing negative test input")
        try:
            extract(altered)
        except ValueError as error:
            check(str(error) == complaint, f"unexpected negative test failure: {error}")
        else:
            raise ValueError("invalid capture accepted")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--check-corrupt-copy", action="store_true")
    args = parser.parse_args()
    if args.output.exists() and args.output.samefile(args.trace):
        parser.error("the output must not overwrite the capture")
    text = args.trace.read_text(encoding="utf-8-sig")
    output = extract(text)
    if args.check_corrupt_copy:
        check_corrupt(text)
    lines = (tag + "\t" + "\t".join(f"{value:08x}" for value in row) for tag, *row in output)
    args.output.write_text("\n".join(lines) + "\n", encoding="ascii")


if __name__ == "__main__":
    main()
