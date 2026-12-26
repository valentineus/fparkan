"""Extract local turret node 19 from the paired AutoDemo AniMesh trace.

python tools/oracle/animesh_local_pose_live.py window-native.log --output turret-node.tsv
"""

import argparse
from pathlib import Path

from animesh_node_live import check, number, read, read_sections, run, word


def turret_rows(trace):
    getters, _ = run(trace)
    expected_pairs = {row[0] for row in getters}
    target_node = 19
    frame = source = None
    before = False
    result = {}
    for tag, header, memory, _ in read_sections(trace):
        if tag == "BEFORE":
            frame = header if number(header, "stage") == 1 else None
            source, before = None, True
            if frame is not None:
                mesh = word(frame, "mesh")
                check(memory[mesh + 0x154] & 0xFF == 0, "unexpected model scale branch")
        elif tag == "AFTER":
            before = False
        elif frame is not None and tag in ("ORDER", "RESOLVED"):
            base = word(frame, "base")
            if word(header, "row") != base + 0x130 * target_node:
                continue
            row = read(memory, base + 0x130 * target_node, 0x130 // 4)
            check(row[:1] == [7] and row[2] == 4, "unexpected mesh component or authored node")
            check(row[0x110 // 4] & 0xFF0000 != 0, "expected per-node animation phases")
            if tag == "ORDER":
                check(before and source is None, "duplicate local pose input")
                source = row
            else:
                seq = number(frame, "seq")
                check(not before and source is not None and seq not in result, "unpaired local pose output")
                result[seq] = (
                    seq, row[2], *source[0x100 // 4:0x110 // 4], *source[0x114 // 4:0x11C // 4],
                    *row[0x11C // 4:0x124 // 4], *row[0xA0 // 4:0xE0 // 4],
                )
    check(result.keys() == expected_pairs, "missing turret matrix for a paired frame")
    return result.values()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if args.trace.resolve() == args.output.resolve():
        parser.error("input and output must differ")
    rows = ["# seq source_node phase_endpoints[4] alpha weight sampled_phases[2] local_matrix[16]"]
    rows.extend("\t".join(f"{value:08x}" for value in row) for row in turret_rows(args.trace))
    args.output.write_text("\n".join(rows) + "\n", encoding="ascii")


if __name__ == "__main__":
    main()
