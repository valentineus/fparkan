"""Extract the first attachment's physical state from one Control trace."""

import argparse
from pathlib import Path

from animesh_node_live import check, number, word
from control_pose_support_live import chunks, extract as validate_capture, snapshot


def extract(source):
    validate_capture(source)
    captures = list(chunks(source))
    [entry] = [(fields, body) for tag, fields, body in captures if tag == "IN"]
    fields, body = entry
    entry_state = snapshot(body, word(fields, "owner"), word(fields, "mesh"))
    first = entry_state["states"][0]
    contacts = [
        word(fields, "row")
        for tag, fields, _ in captures
        if tag == "POINT" and number(fields, "state") == 0
    ]
    check(contacts == [first[39], first[39] + 0x10], "wrong first contact table")
    # The trace shows the source table on entry to 0x19df0. The destination
    # at owner+0x100 and the history backing are not in this capture.
    return (
        ("TABLE", [len(entry_state["states"]), len(contacts), number(fields, "count")]),
        ("SCALE", entry_state["scale"]),
        ("SOURCE_0", first[:39]),
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        check(args.capture.resolve() != args.output.resolve(), "capture and output must differ")
        rows = extract(args.capture.read_text(encoding="utf-8-sig", errors="replace"))
        args.output.write_text(
            "".join(name + "\t" + "\t".join(f"{word:08x}" for word in words) + "\n"
                    for name, words in rows),
            encoding="ascii",
        )
    except (OSError, KeyError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
