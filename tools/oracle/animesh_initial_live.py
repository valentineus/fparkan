"""Extract the AniMesh pose assembly boundaries from the AutoDemo initial capture."""

import argparse
from pathlib import Path
import re

from animesh_node_live import FIELDS, MEM, check, number, read, word


TAG = re.compile(r"^INIT_([A-Z0-9_]+)(?:\s|$)")
STRIDE = 0x130


def sections(text):
    current = None
    for line in text.splitlines():
        if match := TAG.match(line):
            if current is not None:
                yield current
            fields = FIELDS.findall(line)
            check(len(dict(fields)) == len(fields), f"duplicate field in INIT_{match[1]}")
            current = (match[1], dict(fields), {})
        elif current is not None and (match := MEM.fullmatch(line)):
            start = int(match[1], 16)
            for index, raw in enumerate(match[2].split()):
                address = start + index * 4
                check(address not in current[2], f"repeated address {address:08x} in INIT_{current[0]}")
                current[2][address] = int(raw, 16)
    if current is not None:
        yield current


def sections_before_load(all_sections, mesh):
    templates = []
    prepasses = []
    image = None
    for record in all_sections:
        tag, fields, memory = record
        if tag == "MESH_IMAGE":
            image = word(fields, "base")
        if not image or fields.get("mesh") != f"{mesh:08x}":
            continue
        if tag == "A460_RETURN":
            break
        if tag == "TEMPLATE_123E0":
            check(word(fields, "caller") == image + 0xA73D, "wrong template caller")
            component = number(fields, "component")
            row = read(memory, word(fields, "row"), STRIDE // 4)
            check(row[0] == component, "template component differs from its header")
            templates.append((component, row))
        elif tag == "PREPASS_MESH":
            caller = word(fields, "caller") - image
            check(caller in (0x951E, 0xAF33), "unknown prepass caller")
            prepasses.append((number(fields, "count"), caller))
    return templates, prepasses


def mesh_snapshot(all_sections, index, mesh):
    tag, header, mesh_memory = all_sections[index + 1]
    check(tag == "MESH" and word(header, "mesh") == mesh, "missing paired mesh snapshot")
    count, visible, capacity = (number(header, key) for key in ("count", "visible", "capacity"))
    check(count == visible == 33 and visible < capacity, "unexpected AutoDemo mesh dimensions")
    base, order = (word(header, key) for key in ("rows", "order"))
    check(read(mesh_memory, mesh + 0x1A8, 2) == [base, count], "mesh row header disagrees with memory")
    check(read(mesh_memory, mesh + 0x1B8, 3) == [order, visible, capacity], "order header disagrees with memory")
    node_block = all_sections[index + 2:index + 2 + count]
    check(len(node_block) == count, "incomplete node snapshot")
    nodes = []
    for ordinal, (tag, fields, memory) in enumerate(node_block):
        check(tag == "NODE" and number(fields, "ordinal") == ordinal, "unexpected node order")
        nodes.append(read(memory, base + ordinal * STRIDE, STRIDE // 4))
    order_memory = node_block[-1][2]
    ordinals = []
    for address in read(order_memory, order, visible):
        ordinal, remainder = divmod(address - base, STRIDE)
        check(0 <= ordinal < count and remainder == 0, "order entry has no matching node")
        ordinals.append(ordinal)
    check(ordinals == list(range(count)), "unexpected active order")

    return header, mesh_memory, nodes, ordinals


def extract(text):
    completed = re.findall(r"^INIT_CAPTURE_DONE mesh=([0-9a-f]{8})\b", text, re.M)
    check(len(completed) == 1, "expected one initial capture completion")
    mesh = int(completed[0], 16)
    first_prepass = re.search(rf"^INIT_8B30_IN index=0 mesh={mesh:08x}\b", text, re.M)
    check(first_prepass is not None, "expected the first selected mesh prepass")
    all_sections = list(sections(text[:first_prepass.start()]))
    returns = [i for i, (tag, fields, _) in enumerate(all_sections)
               if tag == "A460_RETURN" and word(fields, "mesh") == mesh]
    check(len(returns) == 1, "expected one selected A460 return")
    index = returns[0]
    _, loaded, _ = all_sections[index]
    header, mesh_memory, nodes, ordinals = mesh_snapshot(all_sections, index, mesh)
    count, visible, capacity = (number(header, key) for key in ("count", "visible", "capacity"))
    templates, prepasses = sections_before_load(all_sections, mesh)
    ends = [end for end, caller in prepasses if caller == 0x951E]
    check(prepasses == [(end, caller) for end in ends for caller in (0x951E, 0xAF33)],
          "unpaired component prepass")
    ends += [count]
    check(ends == sorted(set(ends)) and len(templates) + 1 == len(ends),
          "component boundaries do not match the templates")
    components = [0, *(component for component, _ in templates)]
    starts = [0, *ends[:-1]]
    for component, first, end in zip(components, starts, ends, strict=True):
        authored_start = int(component != 0)
        check(all(row[0] == component and row[2] == authored_start + offset
                  for offset, row in enumerate(nodes[first:end])), "component rows disagree with the template")
    for (_, template), first in zip(templates, starts[1:], strict=True):
        check(template[1] == first - 1, "EXTO template has an unexpected ordinal base")
    return [
        ("M", count, visible, capacity, word(loaded, "prepass_flag"),
         *read(mesh_memory, mesh + 0x154, 20),
         *read(mesh_memory, mesh + 0x1E4, 7)),
        *(("C", *entry) for entry in zip(components, starts, ends, strict=True)),
        *(("T", component, *row) for component, row in templates),
        ("O", *ordinals),
        *(("N", ordinal, *node) for ordinal, node in enumerate(nodes)),
    ]


def test_corrupt(text):
    prefix, marker, snapshot = text.partition("\nINIT_A460_RETURN ")
    check(bool(marker), "negative check needs a selected A460 return")
    corrupt, substitutions = re.subn(r"^INIT_NODE ordinal=1\s*$", "INIT_NODE ordinal=0", snapshot,
                                     count=1, flags=re.M)
    check(substitutions == 1, "negative check needs an ordered node")
    try:
        extract(prefix + marker + corrupt)
    except ValueError as error:
        check(str(error) == "unexpected node order", "negative check failed at the wrong boundary")
    else:
        raise ValueError("repeated A460 ordinal was accepted")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--check-corrupt-copy", action="store_true")
    args = parser.parse_args()
    if args.output.exists() and args.output.samefile(args.trace):
        parser.error("the output must not overwrite the capture")
    text = args.trace.read_text(encoding="utf-8-sig")
    records = extract(text)
    if args.check_corrupt_copy:
        test_corrupt(text)
    lines = (tag + "\t" + "\t".join(f"{value:08x}" for value in values) for tag, *values in records)
    args.output.write_text("\n".join(lines) + "\n", encoding="ascii")


if __name__ == "__main__":
    main()
