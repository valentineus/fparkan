"""Extract matched Control route initialization, selection and body steps."""

import argparse
from pathlib import Path
import re

from animesh_node_live import check, number, read, word
from control_first_attachment_live import fields, fp
from control_pose_support_live import memory


TAG = re.compile(r"\bDRIVE_(IMAGES|WEIGHTS_IN|WEIGHTS_OUT|ROUTE_IN|ROUTE_OUT|IDLE|APPLY|STEP_IN|STEP_OUT|CAPTURE_DONE)\s+"
                 r"(?=(?:owner|seq|count|control)=[0-9a-f]+ )")
HEADER = re.compile(r"^DRIVE_(ROUTE_ROWS|GRAPH|REF) (.+)$", re.M)
BYTE_LINE = re.compile(r"^([0-9a-f]{8})  ((?:[0-9a-f]{2}(?:[ -]|$)){1,16})", re.M)


def capture_markers(source):
    matches = list(TAG.finditer(source))
    for i, match in enumerate(matches):
        end = matches[i + 1].start() if i + 1 < len(matches) else len(source)
        head, _, body = source[match.end():end].partition("\n")
        yield match[1], fields(head), body


def header(body, marker):
    records = [fields(match[2]) for match in HEADER.finditer(body) if match[1] == marker]
    check(len(records) == 1, f"expected one {marker} in route snapshot")
    return records[0]


def bytes_at(body, base, length):
    captured = {}
    for match in BYTE_LINE.finditer(body):
        address = int(match[1], 16)
        for index, raw in enumerate(re.findall(r"[0-9a-f]{2}", match[2])):
            check(address + index not in captured, "duplicate byte in visited scratch")
            captured[address + index] = int(raw, 16)
    return [captured[base + i] for i in range(length)]


def route_snapshot(rows, name, values, body, count):
    queue, length, cap = word(values, "queue"), number(values, "length"), number(values, "capacity")
    check(length <= cap <= 128 and bool(cap) == bool(queue), "invalid captured queue backing")
    dump = memory(body)
    queue_words = read(dump, queue, cap)
    graph = header(body, "GRAPH")
    check(number(graph, "count") == count, "unexpected graph width")
    rows.extend((
        (name + "_QUEUE", [length, cap, *queue_words]),
        (name + "_PREDECESSORS", read(dump, word(graph, "predecessors"), count)),
        (name + "_DISTANCES", read(dump, word(graph, "distances"), count)),
        (name + "_VISITED", bytes_at(body, word(graph, "visited"), count)),
        (name + "_FP", fp(body)),
    ))
    return queue_words[:length]


def load_rows(incoming, published, count):
    _, entry, body = incoming
    _, end, end_body = published
    for key in ("owner", "tid", "raw", "working", "count", "contacts"):
        check(word(entry, key) == word(end, key), f"different load owner or backing ({key})")
    check(word(end, "sp") == word(entry, "sp") + 4 and
          word(entry, "raw") != word(entry, "working"), "invalid weight initialization boundary")
    dump = memory(body)
    authored = read(dump, word(entry, "raw"), count * count)
    working = read(memory(end_body), word(end, "working"), count * count)
    physical = word(entry, "records")
    rows = [
        ("WEIGHTS_IN", [count, number(entry, "contacts"), *fp(body)]),
        ("WEIGHTS_OUT", [*fp(end_body), word(end, "cell")]),
    ]
    rows.extend(("WEIGHTS", [i, *authored[i*count:(i+1)*count], *working[i*count:(i+1)*count]]) for i in range(count))
    rows.extend(("STATE", [i, *read(dump, physical + i * 0xa0, 39)]) for i in range(count))
    return rows


def extract(source):
    check(not re.search(r"^DRIVE_ABORT\b|Syntax error", source, re.M), "capture contains an abort")
    records = list(capture_markers(source))
    incoming = [i for i, record in enumerate(records) if record[0] == "WEIGHTS_IN"]
    check(len(incoming) == 1 and incoming[0] > 0, "missing unique live weight initialization")
    index = incoming[0]
    check(records[index - 1][0] == "IMAGES" and records[index + 1][0] == "WEIGHTS_OUT" and
          records[-1][0] == "CAPTURE_DONE", "missing load epoch or completion marker")
    control = word(records[index - 1][1], "control")
    load = records[index][1]
    owner, physical = word(load, "owner"), word(load, "records")
    count = number(load, "count")
    check(count == 53 and number(load, "contacts") == 2, "expected the captured R_M_01 chassis")
    output = load_rows(records[index], records[index + 1], count)
    seq, completed, changes, last = 0, 0, 0, None
    index += 2
    while index < len(records) - 1:
        name, entry, body = records[index]
        next_name, end, end_body = records[index + 1]
        check((name, next_name) == ("ROUTE_IN", "ROUTE_OUT"), "missing or disordered route pair")
        check(number(entry, "seq") == seq == number(end, "seq") and number(entry, "completed") == completed and
              word(entry, "owner") == owner == word(end, "owner") and word(entry, "tid") == word(end, "tid") and
              word(end, "sp") == word(entry, "sp") + 4 and word(entry, "caller") == control + 0xc2fb and
              all(word(entry, k) == word(end, k) for k in ("e4", "current", "flags")), "route pair lost its caller or owner")
        route_rows = header(body, "ROUTE_ROWS")
        output.append(("ROUTE_IN", [seq, *(word(entry, k) for k in ("e4", "dc", "current", "flags", "cell")),
                                    word(route_rows, "action"), number(route_rows, "ref_count")]))
        dump = memory(body)
        active = read(dump, owner + 0x100, 40)
        check(active[-1] == word(route_rows, "contacts"), "active record and contact backing differ")
        check(active[1] == word(entry, "flags"), "active record and flags differ")
        output.append(("ROUTE_ACTIVE", active[:-1]))
        output.append(("ROUTE_VELOCITY", read(dump, owner + 0x1c8, 6)))
        refs = [fields(m[2]) for m in HEADER.finditer(body) if m[1] == "REF"]
        check(number(route_rows, "ref_count") == len(refs) == 2, "incomplete contact references")
        for row, observed in enumerate(refs):
            reference = read(dump, word(route_rows, "refs") + row * 0x5c, 23)
            member = read(dump, word(route_rows, "contacts") + row * 0x10, 4)
            check(number(observed, "seq") == seq and number(observed, "row") == row and
                  (reference[-1] >> 8) & 0xff == word(observed, "byte59"), "contact reference byte differs")
            output.append(("ROUTE_REFERENCE", [row, *reference, *member]))
        route_snapshot(output, "ROUTE_IN", route_rows, body, count)
        delta = word(end, "eax") - physical
        check(0 <= delta < count * 0xa0 and delta % 0xa0 == 0, "could not identify selected route record")
        output.append(("ROUTE_OUT", [seq, delta // 0xa0, word(end, "cell")]))
        queue = route_snapshot(output, "ROUTE_OUT", end, end_body, count)
        index += 2
        if not queue:
            idle, values, _ = records[index]
            check(idle == "IDLE" and number(values, "seq") == seq and word(values, "owner") == owner, "missing idle route")
            index += 1
            seq += 1
            continue

        apply, before, finished = records[index:index + 3]
        check([apply[0], before[0], finished[0]] == ["APPLY", "STEP_IN", "STEP_OUT"], "missing route application or body step")
        for _, values, _ in (apply, before, finished):
            check(number(values, "seq") == seq and word(values, "owner") == owner and
                  word(values, "tid") == word(entry, "tid") and word(values, "e4") == word(entry, "e4"), "apply or step identity differs")
        applied = number(apply[1], "selected")
        check(word(apply[1], "caller") == control + 0xc31d and word(before[1], "caller") == control + 0xc391 and
              word(finished[1], "sp") == word(before[1], "sp") + 4 and number(apply[1], "length") == len(queue) and
              queue[0] == applied == number(before[1], "current") == number(finished[1], "current"), "queued state was not applied")
        output.append(("APPLY", [seq, applied]))
        for step_name, values, step_body in (before, finished):
            dump = memory(step_body)
            roots = read(dump, owner + 0x264, 48)
            step_state = read(dump, owner + 0x100, 39)
            step_queue, step_len, step_cap = read(dump, owner + 0x36c, 3)
            published_root = read(dump, word(entry, "scene") + 0x778, 16)
            check(step_queue == word(end, "queue") and step_len == len(queue) - 1 and
                  step_cap == number(end, "capacity"), "application did not consume one queue entry")
            output.append((step_name, [seq, word(values, "dc"), *fp(step_body), word(values, "cell"),
                                      *step_state, *read(dump, owner + 0x1c8, 6), *roots, *published_root]))
        changes += int(last is not None and last != applied)
        last = applied
        completed += 1
        index += 3
        seq += 1
    done = records[-1][1]
    check(number(done, "outstanding") == 0 and number(done, "count") == completed >= 2 and
          number(done, "changes") == changes > 0, "missing consecutive applied drive states")
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        check(args.capture.resolve() != args.output.resolve() and
              not (args.output.exists() and args.output.samefile(args.capture)), "capture and output paths must differ")
        rows = extract(args.capture.read_bytes().decode("utf-8-sig", errors="replace"))
        args.output.write_text("".join(name + "\t" + "\t".join(f"{value:08x}" for value in values) + "\n"
                                      for name, values in rows), encoding="ascii")
    except (IndexError, KeyError, ValueError, OSError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
