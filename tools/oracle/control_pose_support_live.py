"""Convert one paired Control 19df0 and AniMesh startup capture to replay TSV."""

import argparse
from pathlib import Path
import re

from animesh_node_live import FIELDS, FP, MEM, check, number, read, word


TAG = re.compile(r"\bSUPPORT_(IMAGES|ASSEMBLY|IN|POINT|FLAG|OUT|SETUP_IN|SETUP_OUT|CAPTURE_DONE)\s+")
STATE_COUNT = 53
CONTACT_COUNT = 2
NODES = (5, 12)
ASSEMBLY = ((16, 0), (25, 7), (28, 10), (31, 12), (32, 14), (33, 16))


def chunks(source):
    matches = list(TAG.finditer(source))
    for index, match in enumerate(matches):
        limit = matches[index + 1].start() if index + 1 < len(matches) else len(source)
        first, _, body = source[match.end():limit].partition("\n")
        fields = FIELDS.findall(first)
        check(len(fields) == len(dict(fields)), f"duplicate field in {match[1]}")
        yield match[1], dict(fields), body


def memory(body):
    output = {}
    for line in body.splitlines():
        if not (entry := MEM.search(line)):
            continue
        base = int(entry[1], 16)
        for index, value in enumerate(entry[2].split()):
            address = base + index * 4
            check(address not in output, f"duplicate word {address:08x}")
            output[address] = int(value, 16)
    return output


def fields_in(body, name):
    records = list(re.finditer(rf"^SUPPORT_{name}\s+(.*)$", body, re.M))
    check(len(records) == 1, f"missing or repeated {name}")
    fields = FIELDS.findall(records[0][1])
    check(len(fields) == len(dict(fields)), f"duplicate field in {name}")
    return dict(fields)


def node_words(fields):
    return [word(fields, key) for key in ("flags5", "derived5", "flags12", "derived12")]


def snapshot(body, owner, mesh):
    dump = memory(body)
    [status] = [m.groups() for line in body.splitlines() if (m := FP.fullmatch(line))]
    [mxcsr] = re.findall(r"^mxcsr=([0-9a-f]{8})$", body, re.M)
    table = fields_in(body, "STATE_ROWS")
    check(word(table, "owner") == owner, "wrong state owner")
    check(number(table, "count") == number(table, "physical") == STATE_COUNT, "wrong state count")
    cap = read(dump, owner + 0x394, 1)[0]
    base = read(dump, owner + 0x39C, 1)[0]
    check(cap == STATE_COUNT and base == word(table, "states"), "wrong state-table pointer")
    check(read(dump, owner + 0x38C, 1) == [CONTACT_COUNT], "wrong contact count")
    states = [read(dump, base + index * 0xA0, 40) for index in range(STATE_COUNT)]
    pointers = [row[-1] for row in states]
    check(len(set(pointers)) == STATE_COUNT and all(pointers), "aliased contact records")
    return {
        "nodes": node_words(fields_in(body, "NODES")),
        "fp": [int(value, 16) for value in [*status, mxcsr]],
        "mesh": read(dump, mesh + 0x1E4, 8),
        "owner": read(dump, owner + 0x98, 12),
        "scale": read(dump, owner + 0x53C, 3),
        "states": states,
        "dump": dump,
    }


def extract(source):
    images = None
    before = after = context = setup_in = setup_out = done = None
    assembly, points = [], []
    ref_base = None
    for tag, fields, body in chunks(source):
        check(done is None, f"unexpected {tag} after completion")
        if tag == "IMAGES":
            check(context is None, "module image changed during selected object setup")
            images = (word(fields, "control"), word(fields, "mesh"))
        elif tag == "ASSEMBLY":
            if context is not None and word(fields, "mesh") == context[1]:
                check(after is not None, "component assembly interrupted support initialization")
            assembly.append(fields)
        elif tag == "IN":
            check(context is None and images is not None and all(images), "missing image or duplicate entry")
            owner, mesh, tid, caller, sp = (word(fields, key) for key in ("owner", "mesh", "tid", "caller", "sp"))
            check(caller == images[0] + 0x31987 and number(fields, "count") == 16, "wrong first-attachment boundary")
            preceding = [event for event in assembly if word(event, "mesh") == mesh]
            check(len(preceding) == 1 and number(preceding[0], "count") == 16, "missing preceding root assembly")
            context = owner, mesh, tid, caller, sp
            before = snapshot(body, owner, mesh)
        elif tag == "POINT":
            check(context is not None and after is None, "unpaired transformed point")
            state, contact = divmod(len(points), CONTACT_COUNT)
            check(state < STATE_COUNT, "extra transformed point")
            check(word(fields, "owner") == owner, "wrong transformed point owner")
            check((number(fields, "state"), number(fields, "contact")) == (state, contact), "wrong point order")
            row = word(fields, "row")
            reference = word(fields, "reference")
            check(row == before["states"][state][-1] + contact * 16, "wrong CTLD contact pointer")
            if ref_base is None:
                ref_base = reference
            check(reference == ref_base + contact * 0x5C, "wrong reference pointer")
            dump = memory(body)
            original = read(dump, row, 4)
            ref = read(dump, reference, 23)
            direction_position = read(dump, sp - 0x18, 6)
            check(ref[1] == NODES[contact] and ref[9] == original[0] == contact * 2, "reference CPT mapping changed")
            [sw] = re.findall(r"^fpsw=([0-9a-f]{8})$", body, re.M)
            points.append([state, contact, word(fields, "pivot_z"), int(sw, 16), original, ref, direction_position, None])
        elif tag == "FLAG":
            check(context is not None and after is None and points, "unpaired node-flag call")
            check([word(fields, key) for key in ("owner", "mesh", "tid")] == [owner, mesh, tid], "wrong node-flag identity")
            check(word(fields, "return") == images[0] + 0x1A3B2, "wrong flag writer")
            contact = points[-1][1]
            node = number(fields, "node")
            check(points[-1][-1] is None and node == NODES[contact], "wrong or repeated node-flag call")
            flag = [word(fields, key) for key in ("mode", "mask", "old", "old_derived")]
            check(flag[:2] == [0, 0x10], "wrong node-flag mode or mask")
            points[-1][-1] = [node, *flag]
        elif tag == "OUT":
            check(context is not None and after is None and len(points) == STATE_COUNT * CONTACT_COUNT, "incomplete initialization")
            check([word(fields, key) for key in ("owner", "mesh", "tid", "caller", "sp")] == list(context), "wrong support return")
            check(number(fields, "count") == 16, "node count changed within initialization")
            check(number(fields, "writes") == sum(point[-1] is not None for point in points), "write count changed")
            after = snapshot(body, owner, mesh)
        elif tag in ("SETUP_IN", "SETUP_OUT"):
            check(after is not None and not setup_out, "unpaired final mesh setup")
            check([word(fields, key) for key in ("owner", "mesh", "caller")] == [owner, mesh, images[0] + 0x9041], "wrong final setup identity")
            if tag == "SETUP_IN":
                check(setup_in is None, "duplicate final setup entry")
                setup_in = fields
            else:
                check(setup_in is not None, "missing final setup entry")
                setup_out = fields
        elif tag == "CAPTURE_DONE":
            check(setup_in is not None and setup_out is not None, "missing completed final setup")
            check([word(fields, key) for key in ("owner", "mesh")] == [owner, mesh], "wrong completion identity")
            done = number(fields, "writes")

    check(done is not None and done > 0, "missing completion marker")
    matched = [fields for fields in assembly if word(fields, "mesh") == mesh and word(fields, "tid") == tid]
    check([(number(fields, "count"), number(fields, "component")) for fields in matched] == list(ASSEMBLY), "wrong root and EXTO order")
    check(before["nodes"][::2] == [0, 0] and before["nodes"][1::2] == [1, 1], "wrong flags before first setup")
    check(after["nodes"] == [0x10, 0x01000000] * 2, "wrong flags after first setup")
    check(node_words(matched[0]) == [0, 0] * 2, "flags already set during root assembly")
    check(all(node_words(fields)[::2] == [0x10, 0x10] for fields in matched[1:]), "EXTO lost support flags")
    check(node_words(setup_in) == node_words(setup_out) == node_words(matched[-1]), "final mesh setup changed support flags")
    check(done == sum(point[-1] is not None for point in points), "completion write count changed")
    check([point[-1][3] for point in points[:2]] == [0, 0], "first flag writes were not observed")
    check(before["scale"] == after["scale"], "CPT scale changed")
    references = read(after["dump"], ref_base, CONTACT_COUNT * 23)
    check(references[10:16] == references[33:39] and references[21] == references[44], "unused reference source words differ")
    header = [
        ("FP", [*before["fp"], *after["fp"]]),
        ("MESH", [*before["mesh"], *after["mesh"]]),
        ("SCALE", before["scale"]),
        ("KEY", [*before["owner"][3:8], *after["owner"][3:8]]),
    ]
    rows = []
    for index, (left, right) in enumerate(zip(before["states"], after["states"])):
        check(left[:22] == right[:22] and left[36:] == right[36:], "fixed CTLD state words changed")
        rows.append(("STATE", [index, *left[3:7], *left[22:36], *right[22:36]]))
    for state, contact, pivot, sw, old, ref, result, flag in points:
        check(ref == references[contact * 23:(contact + 1) * 23], "reference changed between evaluation and return")
        # The group's original contact row was recorded at +1a2da. Its later
        # flags and offset were not dumped at the function return.
        rows.append(("POINT", [state, contact, pivot, sw, *old, *ref, *result, *(flag or [])]))
    return header + rows


def check_corrupt(source):
    for pattern, value, expected in (
        (r"(SUPPORT_FLAG [^\n]*return=)[0-9a-f]+", r"\g<1>00000000", "wrong flag writer"),
        (r"(SUPPORT_POINT [^\n]*state=)0 ", r"\g<1>1 ", "wrong point order"),
        (r"(SUPPORT_SETUP_OUT [^\n]*mesh=)[0-9a-f]+", r"\g<1>00000000", "wrong final setup identity"),
    ):
        changed, count = re.subn(pattern, value, source, count=1)
        check(count == 1, "missing negative input")
        try:
            extract(changed)
        except ValueError as error:
            check(str(error) == expected, f"unexpected corruption result: {error}")
        else:
            raise ValueError(f"accepted corruption for {expected}")


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("capture", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--check-corrupt-copy", action="store_true")
    args = cli.parse_args()
    try:
        if args.output.exists() and args.output.samefile(args.capture):
            raise ValueError("the output must not overwrite the capture")
        source = args.capture.read_text(encoding="utf-8-sig")
        rows = extract(source)
        if args.check_corrupt_copy:
            check_corrupt(source)
        lines = (tag + "\t" + "\t".join(f"{value:08x}" for value in row) for tag, row in rows)
        args.output.write_text("\n".join(lines) + "\n", encoding="ascii")
    except (OSError, ValueError, KeyError) as error:
        cli.error(str(error))


if __name__ == "__main__":
    main()
