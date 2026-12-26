"""Pair AutoDemo AniMesh node calls and write numeric replay rows.

python tools/oracle/animesh_node_live.py window-native.log --output replay.tsv
"""

import argparse
from pathlib import Path
import re


TAG = re.compile(r"^POSE_([A-Z_]+)(?:\s|$)")
FIELDS = re.compile(r"\b(\w+)=([0-9a-f]+)(?=\s|$)")
MEM = re.compile(r"(?<!\w)([0-9a-f]{8})  +([0-9a-f]{8}(?: +[0-9a-f]{8}){0,3})\s*$")
FP = re.compile(r"^fpcw=([0-9a-f]{4}).*fpsw=([0-9a-f]{4}).*fptw=([0-9a-f]{4})$", re.I)


def read_sections(path):
    section = None
    for line in path.read_text(encoding="utf-8-sig").splitlines():
        if tag := TAG.match(line):
            if section:
                yield section
            fields = FIELDS.findall(line)
            if len(dict(fields)) != len(fields):
                raise ValueError(f"duplicate field in {tag[1]}")
            section = (tag[1], dict(fields), {}, [])
        if section and (memory := MEM.search(line)):
            start = int(memory[1], 16)
            for index, raw in enumerate(memory[2].split()):
                address = start + index * 4
                if address in section[2]:
                    raise ValueError(f"repeated address {address:08x} in {section[0]}")
                section[2][address] = int(raw, 16)
        if section and (status := FP.match(line)):
            section[3].append(tuple(int(word, 16) for word in status.groups()))
    if section:
        yield section


def word(fields, key):
    return int(fields[key], 16)


def number(fields, key):
    return int(fields[key])


def read(memory, base, count):
    return [memory[base + offset] for offset in range(0, count * 4, 4)]


def check(condition, message):
    if not condition:
        raise ValueError(message)


def finish_getter(frame, before, requested, before_order, after, after_order):
    seq, mesh = number(frame, "seq"), word(frame, "mesh")
    _, pre, pre_mem, _ = before
    _, post, post_mem, _ = after
    stage, node = number(pre, "stage"), number(pre, "node")
    context = f"frame {seq} node {node} stage {stage}"
    check(number(pre, "seq") == number(post, "seq") == seq, f"{context}: seq")
    check(word(pre, "mesh") == word(post, "mesh") == mesh, f"{context}: mesh")
    check(number(post, "stage") == stage + 1 and number(post, "node") == node, f"{context}: pairing")
    pre_base, pre_count = read(pre_mem, mesh + 0x1A8, 2)
    post_base, post_count = read(post_mem, mesh + 0x1A8, 2)
    check((pre_base, pre_count) == (word(pre, "base"), number(pre, "count")), f"{context}: table")
    check(read(pre_mem, mesh + 0x1B8, 2) == [word(pre, "order"), number(pre, "ordered")], f"{context}: order table")
    count = number(pre, "ordered")
    check(len(before_order) == len(after_order) == count, f"{context}: incomplete node rows")
    initial, resolved = {}, {}
    for index, (left, right) in enumerate(zip(before_order, after_order)):
        _, lhead, lmem, _ = left
        _, rhead, rmem, _ = right
        check(number(lhead, "index") == number(rhead, "index") == index, f"{context}: order index")
        source, target = word(lhead, "row"), word(rhead, "row")
        left_node, left_rem = divmod(source - pre_base, 0x130)
        right_node, right_rem = divmod(target - post_base, 0x130)
        check(0 <= left_node < pre_count and 0 <= right_node < post_count and not (left_rem or right_rem), f"{context}: row address")
        check(left_node not in initial and right_node not in resolved, f"{context}: repeated row")
        initial[left_node] = read(lmem, source, 0x130 // 4)
        resolved[right_node] = read(rmem, target, 0x130 // 4)
    check(requested is not None, f"{context}: missing requested node dump")
    check(read(requested, pre_base + 0x130 * node, 0x130 // 4) == initial[node], f"{context}: requested node")
    out, eax = word(post, "out"), word(post, "eax")
    check(out == post_base + 0x130 * node + 0x60, f"{context}: output pointer")
    check(eax == post_count, f"{context}: EAX")
    check(read(post_mem, out, 16) == resolved[node][0x60 // 4:0xA0 // 4], f"{context}: output matrix")
    return (seq, stage, mesh, node, pre_base, pre_count, post_base, post_count, out, eax), initial


def run(path):
    frames, samples, gets, rows_before = {}, {}, [], {}
    images = {}
    before = after = None
    requested = None
    left, right = [], []
    pairs = set()
    done = None
    for section in read_sections(path):
        tag, fields, memory, fp = section
        check(done is None, f"unexpected POSE_{tag} after completion")
        if tag == "IMAGE":
            epoch = number(fields, "epoch")
            check(epoch == len(images) + 1, "non-contiguous POSE_IMAGE epoch")
            images[epoch] = word(fields, "control")
        elif tag == "FRAME":
            seq = number(fields, "seq")
            check(seq == len(frames), "non-contiguous POSE_FRAME")
            check(len(gets) == 2 * seq and before is None, "interrupted frame")
            check(number(fields, "epoch") == len(images), "POSE_FRAME belongs to a stale epoch")
            if frames:
                check(all(fields[key] == frames[0][key] for key in ("epoch", "tid", "device", "owner", "mesh")),
                      "POSE_FRAME changed identity")
            frames[seq] = fields
        elif tag == "BEFORE":
            check(before is None, "new POSE_BEFORE before the preceding pair completed")
            check(number(fields, "seq") + 1 == len(frames), "unexpected getter frame")
            before, requested, left = section, None, []
        elif tag == "REQUEST_ROW":
            check(before is not None and requested is None and not left, "unpaired requested node row")
            requested = memory
        elif tag == "ORDER":
            check(before is not None and after is None, "orphan POSE_ORDER")
            left.append(section)
        elif tag == "AFTER":
            check(before is not None and after is None, "unpaired POSE_AFTER")
            after, right = section, []
        elif tag == "RESOLVED":
            check(after is not None, "orphan POSE_RESOLVED")
            right.append(section)
            if len(right) == number(before[1], "ordered"):
                seq = number(before[1], "seq")
                snapshot, initial = finish_getter(frames[seq], before, requested, left, after, right)
                stage = snapshot[1]
                check((seq, stage) not in pairs and stage in (1, 3), "invalid or duplicate phase")
                if stage == 1:
                    rows_before[seq] = snapshot[4], initial
                else:
                    check((seq, 1) in pairs, "second getter arrived before first")
                pairs.add((seq, stage))
                gets.append(snapshot)
                before = after = None
        elif tag == "SET":
            check(before is None, "phase setter interrupted node getter capture")
            key = (number(fields, "seq"), word(fields, "mesh"), number(fields, "node"))
            check(key[0] == len(frames) and len(gets) == 2 * len(frames), f"misplaced setter {key}")
            check(len(fp) == 1 and fp[0][0] == 0x007F and fp[0][2] == 0xFFFF, f"unsupported setter FP state {key}")
            check(len(memory) == 12, f"incomplete setter words {key}")
            samples.setdefault(key, []).append((fields, read(memory, min(memory), 12), fp[0][1], min(memory)))
        elif tag == "CAPTURE_DONE":
            done = fields
        elif tag.startswith("REJECTED"):
            raise ValueError(f"capture rejected {tag}")
    check(done is not None and before is None and after is None, "incomplete node capture")
    check(len(frames) == number(done, "pairs") and len(gets) == 2 * len(frames), "missing getter replay")
    setters = []
    for (seq, mesh, node), updates in samples.items():
        frame = frames[seq]
        check(word(frame, "mesh") == mesh, f"setter {seq} {node}: wrong mesh")
        caller = images[number(frame, "epoch")] + 0x21C9A
        base, nodes = rows_before[seq]
        row = nodes[node]
        following = [raw for _, raw, _, _ in updates[1:]] + [row[0x100 // 4:]]
        for (fields, raw, status, address), observed in zip(updates, following):
            check(address == base + 0x130 * node + 0x100, f"setter {seq} {node}: wrong address")
            check(word(fields, "caller") == caller, f"setter {seq} {node}: wrong caller")
            setters.append((seq, mesh, node, *raw[:4], raw[4] & 0xFF, raw[5], raw[6], raw[10],
                            word(fields, "alpha"), word(fields, "weight"), word(fields, "dirty"),
                            status, observed[5], observed[6]))
    check(len(setters) == number(done, "setters"), "missing phase setter replay")
    return gets, setters


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    gets, setters = run(args.trace)
    rows = ["# G seq stage mesh node pre_base pre_count post_base post_count out eax",
            "# S seq mesh node endpoints[4] valid alpha weight metric request_alpha request_weight dirty sw observed_alpha observed_weight"]
    for tag, vectors in (("G", gets), ("S", setters)):
        rows.extend(tag + "\t" + "\t".join(f"{value:08x}" for value in row) for row in vectors)
    args.output.write_text("\n".join(rows) + "\n", encoding="ascii")
    print(f"Paired {len(gets)} node getters and {len(setters)} phase setters into {args.output}")


if __name__ == "__main__":
    main()
