"""Extract a physical tag-9 INTO and its effect calls from one AutoDemo run."""

import argparse
from pathlib import Path
import re

from animesh_node_live import FIELDS, MEM, check, number, read, word


def events(lines):
    tag = None
    for line in lines:
        if line.startswith(("PAIR_", "FX_", "PAIRS_END ")):
            if tag:
                yield tag, fields, memory
            tag = line.split()[0]
            fields = FIELDS.findall(line)
            check(len(dict(fields)) == len(fields), f"{tag}: duplicate field")
            fields = dict(fields)
            memory = {}
        elif tag and (match := MEM.search(line)):
            for i, value in enumerate(match[2].split()):
                at = int(match[1], 16) + 4 * i
                check(at not in memory, f"{tag}: repeated address")
                memory[at] = int(value, 16)
    if tag:
        yield tag, fields, memory


def extract(lines):
    check(not any(re.search(r"syntax error|couldn.t resolve|memory access error|access violation",
                            line, re.I) for line in lines), "incomplete CDB capture")
    records = iter(events(lines))

    def take(expected):
        tag, fields, memory = next(records)
        check(tag == expected, f"{tag}: expected {expected}")
        return fields, memory

    def pair(n):
        fields, memory = take("PAIR_IN")
        check(number(fields, "n") == n and word(fields, "ret") == 0x21DB1, "record reader")
        this = word(fields, "self")
        args = [word(fields, name) for name in ("first", "second")]
        check(args[1] == args[0] + 32 and args[0] != 0, "descriptor pair")
        return (this, word(fields, "owner"), word(fields, "cached"),
                read(memory, this + 0xCC, 20), read(memory, args[0], 16))

    for n in range(1, 7):
        pair(n)
    this, owner, _, initial, first = pair(7)
    marker, _ = take("FX_DEVICE")
    base = word(marker, "base")
    check(this and this == word(marker, "self") and not owner and base, "initial receiver")
    check(initial[:3] == [0xFFFFFFFF] * 3, "constructor instance IDs")
    check(not (initial[4] & 255 or initial[12] & 255), "constructor names")
    result = [("initial", initial), ("first", first)]
    manager = None
    physical = None
    for call in range(5):
        n = 7 if call < 4 else 8
        if call == 4:
            device, owner, cached, before, names = pair(n)
            check((device, owner, cached) == (this, physical, manager), "bound receiver")
            result.extend([("before", before), ("second", names)])
        for index in range(3):
            def callback(kind):
                fields, memory = take(kind)
                check(number(fields, "slot") == index and number(fields, "pair") == n,
                      f"{kind}: wrong slot or time")
                if manager is not None:
                    check(word(fields, "mgr") == manager, f"{kind}: manager")
                return fields, memory
            if call:
                fields, _ = callback("FX_DELETE")
                result.append(("delete", [manager, word(fields, "id")]))
            fields, memory = callback("FX_FIND")
            current = word(fields, "owner")
            if manager is None:
                manager = word(fields, "mgr")
                physical = current
            check(manager and current and physical == current and word(fields, "live") == manager,
                  "live effect manager")
            check(word(fields, "src") == this + 0xDC and word(fields, "name") == this + 0xFC,
                  "lookup arguments")
            result.append(("find", [manager] + read(memory, this + 0xDC, 16)))
            fields, _ = callback("FX_CREATE")
            result.append(("create", [manager] + [word(fields, name) for name in
                                                  ("resource", "handler", "reserved", "id")]))
    fields, memory = take("PAIR_OUT")
    check(number(fields, "n") == 8 and word(fields, "self") == this
          and word(fields, "cached") == manager and word(fields, "owner") == physical,
          "setter return")
    result.append(("after", [manager, word(fields, "flags")] + read(memory, this + 0xCC, 20)))
    end, _ = take("PAIRS_END")
    check(number(end, "n") == 8 and word(end, "base") == base, "end marker")
    check(next(records, None) is None, "unexpected trailing records")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        check(args.capture.resolve() != args.output.resolve() and
              not (args.output.exists() and args.output.samefile(args.capture)),
              "output would overwrite input")
        records = extract(args.capture.read_text(encoding="utf-8-sig").splitlines())
        args.output.write_text("".join(
            key + "".join(f"\t{x:08x}" for x in values) + "\n" for key, values in records
        ), encoding="ascii")
    except (OSError, StopIteration, KeyError, ValueError) as error:
        parser.error(f"invalid tag-9 trace: {error}")


if __name__ == "__main__":
    main()
