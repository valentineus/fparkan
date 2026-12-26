"""Normalize the first AutoDemo placement ray and its two child queries."""

import argparse
import os
from pathlib import Path
import re
from tempfile import TemporaryDirectory

from animesh_collision_live import FPU_FIELDS, block, dwords, entry, fpu, named


EXTRA = (
    "PRE_GROUND ", "PRIMARY_GRID ", "MESH_SPHERE_IN ", "MESH_SPHERE_OUT ",
    "BUILDING_SCRATCH_IN ", "BUILDING_SCRATCH_OUT ",
)


def additional_records(records, world, point, grid, sphere, sphere_output, building):
    pre, pre_lines = records[EXTRA[0]]
    primary, primary_lines = records[EXTRA[1]]
    enter, enter_lines = records[EXTRA[2]]
    leave, leave_lines = records[EXTRA[3]]
    warm, warm_lines = records[EXTRA[4]]
    finished, finished_lines = records[EXTRA[5]]
    pre_data = dwords(pre_lines)
    arguments = block(pre_data[:5], pre["esp"], 5)
    placement = block(pre_data[5:21], pre["placement"] + 4, 16)
    top, = block(pre_data[21:], pre["provider"] + 0xc, 1)
    if (pre["tid"] != world["tid"] or arguments[:2] != point[:2] or top != point[2]
            or [placement[3], placement[7]] != arguments[:2]):
        raise ValueError("pre-ground input does not belong to the recorded ray")
    primary_grid = block(dwords(primary_lines), primary["grid"], 10)
    if (primary["receiver"] != primary["scene"] + 0x134 or primary_grid != grid
            or primary["scene"] != records["PROVIDER_IN seq=1 "][0]["scene"]):
        raise ValueError("primary provider and child query did not share the grid")
    if (
        any(leave[name] != enter[name] for name in ("outer", "inner", "mesh", "out"))
        or enter["outer"] != sphere["provider"] or enter["outer"] != building["provider"]
        or enter["inner"] != enter["mesh"] + 4 or enter["method"] != world["ani"] + 0x14580
        or enter["out"] != sphere["output"] or enter["mode"] != 2 or leave["eax"] != sphere["eax"]
    ):
        raise ValueError("mismatched inner and outer sphere call")
    sphere_data = dwords(enter_lines)
    local = block(sphere_data[:4], enter["mesh"] + 0x114, 4)
    basis = block(sphere_data[4:20], enter["mesh"] + 0x164, 16)
    initial = block(sphere_data[20:], enter["out"], 4)
    result = block(dwords(leave_lines), leave["out"], 4)
    sphere_after = fpu(leave_lines)
    if result != sphere_output or sphere_after != fpu(records["LAND_CHILD_SPHERE "][1]):
        raise ValueError("inner sphere response differs at the outer call boundary")
    if initial != [0] * 4 or local[3] != result[3] or local[3] != leave["eax"]:
        raise ValueError("unexpected sphere input initialization or radius publication")
    scratch = world["ani"] + 0x27178
    before = block(dwords(warm_lines), scratch, 4)
    after = block(dwords(finished_lines)[:4], scratch, 4)
    if not (
        warm["scene"] == finished["scene"] == building["scene"]
        and warm["module"] == finished["module"] == world["ani"]
        and warm["flags"] == finished["flags"] and warm["flags"] & 1
        and before == after and before[0] == world["ani"] + 0x2061c
        and before[1] != 0 and before[2] == 0 and before[3] != 0 and finished["eax"] == 0
    ):
        raise ValueError("inconsistent warm building scratch")
    return [
        ["pre-ground", *arguments, *placement, top],
        ["primary-grid", primary["scene"], primary["receiver"], primary["grid"],
         primary["rows"], primary["children"], *primary_grid],
        ["mesh-sphere", enter["outer"], enter["inner"], enter["mesh"], enter["method"],
         enter["mode"], enter["out"], leave["eax"], *local, *basis, *initial, *result],
        ["building-scratch-before", warm["module"], warm["flags"], warm["output"], *before],
        ["building-scratch-after", finished["module"], finished["flags"], finished["eax"], *after],
        ["fpu", "pre-ground", *fpu(pre_lines)],
        ["fpu", "mesh-sphere-before", *fpu(enter_lines)],
        ["fpu", "mesh-sphere-after", *sphere_after],
    ]


def parse(text):
    lines = text.splitlines()
    if re.search(r"Syntax error in |Unable to read memory|Couldn't resolve error", text):
        raise ValueError("debugger reported a capture error")
    markers = [
        "GROUND_BEGIN ", "PROVIDER_IN seq=1 ", "PROVIDER_OUT seq=1 ", "LAND_CHILD_ROW ",
        "LAND_CHILD_SPHERE ", "WORLD_CHILD_OUT seq=1 ", "PROVIDER_IN seq=2 ",
        "PROVIDER_OUT seq=2 ", "WORLD_CHILD_OUT seq=2 ", "GROUND_DONE ",
    ]
    sequence = markers
    extended = any(line.startswith(EXTRA) for line in lines)
    if extended:
        sequence = [
            EXTRA[0], *markers[:2], EXTRA[1], *markers[2:4], *EXTRA[2:4], *markers[4:8],
            EXTRA[4], markers[8], EXTRA[5], markers[9],
        ]
    positions = [entry(lines, marker) for marker in sequence]
    if positions != sorted(positions) or lines.count("quit:") != 1:
        raise ValueError("unpaired terrain provider records")
    records = {
        marker: (named(lines[start]), lines[start + 1 : end])
        for marker, start, end in zip(sequence, positions, positions[1:] + [len(lines)])
    }
    world, _ = records[markers[0]]
    landscape, inbound = records[markers[1]]
    primary, primary_out_lines = records[markers[2]]
    row, row_lines = records[markers[3]]
    sphere, sphere_lines = records[markers[4]]
    land_out, land_out_lines = records[markers[5]]
    building, _ = records[markers[6]]
    building_out, building_out_lines = records[markers[8]]
    finished, _ = records[markers[9]]
    # The same section later contains the final ground echo and another x87
    # dump. Restrict this record to its own first memory and register packet.
    fpu_start = next((index for index, line in enumerate(building_out_lines) if FPU_FIELDS.search(line)), None)
    if fpu_start is None:
        raise ValueError("missing building response x87 state")
    fpu_end = next(
        (index + 1 for index in range(fpu_start + 1, len(building_out_lines))
         if "st7=" in building_out_lines[index]),
        None,
    )
    if fpu_end is None:
        raise ValueError("incomplete building response x87 state")
    land = row["landscape"]
    if (
        landscape["provider"] != land + 0x138 or landscape["scene"] != land + 4
        or primary["provider"] != landscape["provider"] or primary["scene"] != landscape["scene"]
        or primary["eax"] != 1
    ):
        raise ValueError("+12200 did not receive the landscape's active IID18")
    if row["row"] != row["table"] + row["byte_offset"] or row["byte_offset"] % 12 != 0:
        raise ValueError("invalid recorded row offset")
    if not (row["count"] == 1 and row["cap"] >= 1 and sphere["row_offset"] == 0):
        raise ValueError("invalid landscape candidate backing")
    data = dwords(row_lines)
    if len(data) != 17 + row["count"]:
        raise ValueError("incomplete point, grid or landscape row")
    point = block(data[:7], data[0][0], 7)
    ray = dwords(inbound)
    if point[:3] != point[3:6] or point[6] != 0 or point[:3] != [value for _, value in ray[:3]]:
        raise ValueError("unexpected non-point child query")
    grid = block(data[7:17], row["grid"], 10)
    row_list = block(data[17:], row["data"], row["count"])
    land_list = block(dwords(land_out_lines), land_out["list"], land_out["count"])
    primary_hit = block(dwords(primary_out_lines), primary["hit"], 9)
    if not (
        land_out["scene"] == landscape["scene"] and land_out["vmt"] == world["terrain"] + 0x64474
        and land_out["call"] == world["terrain"] + 0x552e0
        and building_out["scene"] == building["scene"] and building_out["list"] == building["scene"]
        and building_out["vmt"] == world["terrain"] + 0x6551c
        and building_out["call"] == world["terrain"] + 0x33050
        and building_out["count"] == 0 and not dwords(building_out_lines[:fpu_start])
        and row["scratch"] == land_out["list"] and row["scratch_count"] == 0
        and row["scratch_cap"] >= len(land_list)
        and land_list == [building["scene"]] and row_list[sphere["row_offset"] // 4] == building["scene"]
        and finished["providers"] == 2 and finished["eax"] == 1
    ):
        raise ValueError("unexpected child publication or candidate order")
    sphere_output = block(dwords(sphere_lines), sphere["output"], 4)
    rows = [
        ["primary-hit", *primary_hit],
        ["row", str(row["byte_offset"] // 12), row["table"], row["row"], row["data"],
         row["count"], row["cap"], row["scratch"], row["scratch_count"], row["scratch_cap"], *row_list],
        ["point", *point], ["grid", *grid],
        ["sphere", sphere["row_offset"], sphere["provider"], sphere["eax"], *sphere_output],
        ["children", "1", land_out["scene"], land_out["count"], land_out["list"], *land_list],
        ["children", "2", building_out["scene"], building_out["count"], building_out["list"]],
        ["fpu", "primary-provider", *fpu(primary_out_lines)],
        ["fpu", "row", *fpu(row_lines)],
        ["fpu", "sphere", *fpu(sphere_lines)],
        ["fpu", "land", *fpu(land_out_lines)],
        ["fpu", "building", *fpu(building_out_lines[fpu_start:fpu_end])],
    ]
    if extended:
        rows.extend(additional_records(records, world, point, grid, sphere, sphere_output, building))
    return rows


def write_output(path, rows):
    text = "".join(
        "\t".join(f"{word:08x}" if isinstance(word, int) else word for word in row) + "\n"
        for row in rows
    )
    with path.open("x", encoding="ascii", newline="\n") as output:
        output.write(text)


def verify_rejections(text, rows):
    bad_pair = text.replace("WORLD_CHILD_OUT seq=2 ", "WORLD_CHILD_OUT seq=1 ", 1)
    invalid = [bad_pair]
    if "MESH_SPHERE_OUT " in text:
        wrong_inner = re.sub(r"^(MESH_SPHERE_OUT .* inner=)[0-9a-f]{8}", r"\g<1>00000000", text, flags=re.M)
        assert wrong_inner != text
        invalid.append(wrong_inner)
    for input_text in invalid:
        try:
            parse(input_text)
        except ValueError:
            pass
        else:
            raise AssertionError("mispaired response accepted")
    with TemporaryDirectory() as directory:
        original = Path(directory) / "capture.log"
        original.write_bytes(b"capture sentinel")
        hardlink = original.with_name("linked.tsv")
        os.link(original, hardlink)
        for output in (original, hardlink):
            try:
                write_output(output, rows)
            except FileExistsError:
                pass
            else:
                raise AssertionError(f"existing capture path overwritten: {output}")
        assert original.read_bytes() == b"capture sentinel"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("output", type=Path, help="new TSV file")
    parser.add_argument("--self-test", action="store_true", help="check malformed pairs and output aliases")
    args = parser.parse_args()
    try:
        text = args.log.read_text(encoding="ascii", errors="replace")
        rows = parse(text)
        if args.self_test:
            verify_rejections(text, rows)
        write_output(args.output, rows)
    except (OSError, ValueError, KeyError) as error:
        parser.exit(1, f"terrain_children_live: {error}\n")
