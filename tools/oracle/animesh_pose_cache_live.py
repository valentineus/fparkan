"""Extract complete AniMesh matrix refresh inputs and outputs from a capture."""

import argparse
from pathlib import Path

from animesh_node_live import check, finish_getter, number, read, read_sections, word


def rows(trace):
    frame = before = requested = after = None
    finished = False
    emitted = 0
    for section in read_sections(trace):
        tag, fields, memory, _ = section
        check(not finished, f"unexpected POSE_{tag} after completion")
        if tag == "FRAME":
            check(before is None and emitted == 2 * number(fields, "seq"), "interrupted frame")
            frame = fields
        elif tag == "BEFORE":
            check(frame is not None and before is None, "interrupted getter")
            before, requested, left, right = section, None, [], []
        elif tag == "REQUEST_ROW":
            check(before is not None and requested is None and not left, "unpaired request row")
            requested = memory
        elif tag == "ORDER":
            check(before is not None and after is None, "unpaired ordered row")
            left.append(section)
        elif tag == "AFTER":
            check(before is not None and after is None, "unpaired getter result")
            after = section
        elif tag == "RESOLVED":
            check(after is not None, "unpaired resolved row")
            right.append(section)
            if len(right) != number(before[1], "ordered"):
                continue
            snapshot, initial = finish_getter(frame, before, requested, left, after, right)
            seq, stage, mesh, node, pre_base, pre_count, post_base, post_count, _, _ = snapshot
            check((seq, stage) == (emitted // 2, 1 + 2 * (emitted % 2)), "unexpected getter order")
            check(pre_count == post_count == len(left), "capture must contain every node")
            check(read(before[2], mesh + 0x1B8, 2) == read(after[2], mesh + 0x1B8, 2), "changed order table")
            yield ("M", seq, stage, node, pre_count,
                   *read(before[2], mesh + 0x154, 4), *read(before[2], mesh + 0x164, 16),
                   *read(before[2], mesh + 0x1E4, 7), *read(after[2], mesh + 0x1E4, 7))
            for lsection, rsection in zip(left, right):
                old_id = (word(lsection[1], "row") - pre_base) // 0x130
                new_addr = word(rsection[1], "row")
                new_id = (new_addr - post_base) // 0x130
                check(old_id == new_id, "changed node order")
                yield ("N", old_id, *initial[old_id], *read(rsection[2], new_addr, 0x130 // 4))
            emitted += 1
            before = after = None
        elif tag == "CAPTURE_DONE":
            check(before is None and emitted == 2 * number(fields, "pairs"), "incomplete capture")
            finished = True
        elif tag.startswith("REJECTED"):
            raise ValueError(f"capture rejected {tag}")
    check(finished, "missing capture completion")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    records = list(rows(args.trace))
    lines = (record[0] + "\t" + "\t".join(f"{value:08x}" for value in record[1:]) for record in records)
    args.output.write_text("\n".join(lines) + "\n", encoding="ascii")


if __name__ == "__main__":
    main()
