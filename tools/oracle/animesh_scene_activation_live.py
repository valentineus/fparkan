"""Extract the paired AniMesh scene activations from an owner-activation capture."""

import argparse
from pathlib import Path
import re

from animesh_node_live import check, number, read, word
from control_first_attachment_live import fields
from control_pose_support_live import memory


SLOTS = (0x140, 0x174, 0x16c, 0x170, 0x158, 0x15c, 0x178, 0x184, 0x17c, 0x180, 0x150)
TAG = re.compile(r"\bSCENE_ACTIVATION_(IN|SLOT|OUT)\s+(?=seq=[01] )")
STATUS = ("cw", "sw", "tw", "mxcsr")


def status(values):
    return [word(values, key) for key in STATUS]


def extract(source):
    matches = list(TAG.finditer(source))
    count = len(SLOTS)
    pattern = ("IN", *("SLOT" for _ in SLOTS), "OUT")
    check(tuple(m[1] for m in matches) == pattern * 2, "missing or disordered scene activation markers")
    records = []
    for i, match in enumerate(matches):
        stop = matches[i + 1].start() if i + 1 < len(matches) else len(source)
        header, _, tail = source[match.end():stop].partition("\n")
        records.append((fields(header), tail))
    first, second = records[0][0], records[len(pattern)][0]
    scene, tid = word(first, "scene"), word(first, "tid")
    ani = word(first, "eip") - 0x1a80
    world = word(first, "caller") - 0x7d1d
    check(all((scene, tid, ani, world)), "invalid scene activation identity")
    check(word(first, "payload") == 0 and word(second, "payload") != 0, "wrong activation payload sequence")
    scene_set = re.search(r"\bPLACEMENT_SCENE_SET_OUT scene=([0-9a-f]{8})\b", source)
    first_prepass = re.search(r"\bPLACEMENT_9510 seq=1 mesh=[0-9a-f]{8} scene=([0-9a-f]{8})\b", source)
    check(scene_set is not None and first_prepass is not None and
          int(scene_set[1], 16) == int(first_prepass[1], 16) == scene,
          "placement and prepass do not use the activation scene")
    check(matches[count + 1].end() < scene_set.start() < matches[len(pattern)].start() < first_prepass.start(),
          "activation must bracket the scene setter and precede the first prepass")

    output = []
    for seq in (0, 1):
        begin = seq * len(pattern)
        (entry, entry_tail), *observed, (finished, finish_tail) = records[begin:begin + len(pattern)]
        payload = word(entry, "payload")
        check(all(number(value, "seq") == seq and word(value, "scene") == scene and
                  word(value, "tid") == tid and word(value, "payload") == payload
                  for value, _ in [records[begin], *observed, (finished, finish_tail)]),
              f"activation {seq} identity drifted")
        caller = world + (0x7d1d if seq == 0 else 0x7e71)
        check(word(entry, "caller") == word(finished, "caller") == caller and
              word(entry, "sp") == word(finished, "sp") != 0 and word(entry, "eip") == ani + 0x1a80 and
              word(finished, "eip") == ani + 0x1b8e, f"activation {seq} ABI boundary differs")

        # The snapshots immediately follow their markers. Later scene work in
        # the same major marker interval can revisit the same address.
        for label, values, tail in (("ENTRY", entry, entry_tail), ("RETURN", finished, finish_tail)):
            lines = tail.splitlines()[:6]
            data = read(memory("\n".join(lines)), scene + 0x138, 0x15)
            check(data[0] == word(values, "qi_out"), f"wrong IID6 out field at activation {seq} {label}")
            if label == "ENTRY":
                output.append(("IN", [seq, payload, word(values, "eax"), data[0], word(values, "parent"),
                                      *status(values)]))
                output.append(("SLOTS_IN", [seq, *(data[(slot - 0x138) // 4] for slot in SLOTS)]))
            else:
                snapshot_after = data
        preceding = entry if seq else None
        for index, ((values, _), offset) in enumerate(zip(observed, SLOTS)):
            check(number(values, "index") == index and word(values, "slot") == offset and
                  word(values, "eip") == ani + 0x1aa7 + 0x15 * index,
                  f"activation {seq}: wrong join for slot {offset:#x}")
            recv, handler = word(values, "recv"), word(values, "handler")
            check(bool(recv) == bool(handler), f"activation {seq}: invalid slot {offset:#x}")
            if preceding is entry or (preceding is not None and word(preceding, "recv") == 0):
                check(status(preceding) == status(values) and word(preceding, "eax") == word(values, "eax") and
                      word(preceding, "qi_out") == word(values, "qi_out"),
                      f"activation {seq}: state changed without a callback")
            output.append(("SLOT", [seq, index, offset, recv, handler, word(values, "eax"),
                                    word(values, "qi_out"), *status(values)]))
            preceding = values
        if word(preceding, "recv") == 0:
            check(status(preceding) == status(finished) and word(preceding, "eax") == word(finished, "eax") and
                  word(preceding, "qi_out") == word(finished, "qi_out"),
                  f"activation {seq}: return changed after a null slot")
        output.append(("OUT", [seq, payload, word(finished, "eax"), word(finished, "qi_out"),
                               word(finished, "parent"), *status(finished)]))
        output.append(("SLOTS_OUT", [seq, *(snapshot_after[(slot - 0x138) // 4] for slot in SLOTS)]))
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        check(args.capture.resolve() != args.output.resolve() and
              not (args.output.exists() and args.output.samefile(args.capture)),
              "capture and output paths must differ")
        rows = extract(args.capture.read_text(encoding="utf-8-sig"))
        args.output.write_text("".join(
            name + "\t" + "\t".join(f"{value:08x}" for value in values) + "\n"
            for name, values in rows), encoding="ascii")
    except (OSError, KeyError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
