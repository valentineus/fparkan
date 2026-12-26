"""Convert the paired six-part AniMesh pose observer log to TSV.

Usage: python -B tools/oracle/animesh_pose_events_live.py window-native.log pose-events.tsv
"""

import argparse
import csv
from pathlib import Path
import re


NODES = (16, 25, 28, 31, 32, 33)
DWORD = r"[0-9a-fA-F]{8}"
DUMP = re.compile(rf"^({DWORD})\s+({DWORD}(?:\s+{DWORD})*)\s*$")
OBSERVATION = re.compile(r"POSE_EVENTS_([A-Z0-9_]+) ((?:[a-z_][a-z_0-9]*=[0-9a-fA-F,]+ ?)+)$")
STAGES = (
    "IN", "ROOT_IN", "AE10", "AE10", "QUERY_IN", "QUERY_OUT", "OUT", "ROOT_OUT", "NODE_WORLD"
)
FIELDS = (
    "part nodes mesh scene caller phase_dirty world_dirty bounds_dirty_before bounds_dirty_after "
    "radius scene_before scene_at_query children_before child_count_before "
    "notify4 notify5 qi_outer qi_receiver qi_dispatch qi_out qi_eax qi_provider "
    "in_cw in_sw in_tw in_mxcsr qi_cw qi_sw qi_tw qi_mxcsr out_cw out_sw out_tw out_mxcsr "
    "scale_on_before scale_before scale_on_after scale_after root_before root_after "
    "node0_world last_node last_node_world state_writer state_before state_after "
    "first_cpt_node scene_state_at_cpt scene_outer local_iid17 child raw_joint "
    "notify4_cw notify4_sw notify4_tw notify4_mxcsr notify5_cw notify5_sw notify5_tw notify5_mxcsr"
).split()


def parse(path):
    lines = path.read_text(encoding="utf-8-sig", errors="replace").splitlines()
    i = 0
    rows = []
    active = None
    stage = 0
    before = None
    at_query = None
    writer = None
    state_after = None
    cpt = None
    cpt_state = None
    done = None
    modules = {}
    child = None
    snapshots = 0
    child_snapshots = 0

    def require(condition, description):
        if not condition:
            raise ValueError(f"{path}:{i}: {description}")

    def number(fields, key, base=16):
        require(key in fields, f"missing field {key}")
        return int(fields[key], base)

    def words(count, address=None):
        nonlocal i
        joined = []
        for offset in range(0, count, 4):
            require(i < len(lines), "truncated DWORD dump")
            match = DUMP.fullmatch(lines[i])
            i += 1
            require(match is not None, "invalid DWORD dump")
            address = int(match[1], 16) if address is None else address
            require(int(match[1], 16) == address + offset * 4, "different DWORD dump address")
            row = match[2].split()
            require(len(row) == min(count - offset, 4), "wrong DWORD count on line")
            joined.extend(row)
        return address, ",".join(joined).lower()

    while i < len(lines):
        line = lines[i]
        match = OBSERVATION.search(line)
        i += 1
        require(re.search(r'POSE_EVENTS_ABORT [^"]+$', line) is None, "capture aborted")
        if not match:
            module = re.match(r"^ModLoad: ([0-9a-fA-F]{8}) .*\\(terrain|animesh)\.dll\s*$", line, re.I)
            if module:
                modules[module[2].lower()] = int(module[1], 16)
            continue
        tag, values = match.groups()
        values = dict(token.split("=") for token in values.split())
        if tag == "CHILD" and number(values, "phase", 10) == 1:
            require(active is not None and before is not None, "child outside scene snapshot")
            require(number(values, "part", 10) == active["part"], "child part mismatch")
            require(number(values, "ordinal", 10) == 0 and number(at_query, "count", 10) == 1,
                    "unexpected child slot")
            require(snapshots == child_snapshots + 1, "duplicate child or omitted entry")
            base = modules.get("terrain")
            require(base is not None and number(values, "vtable") == base + 0x66558 and
                    number(values, "query_joint") == base + 0x55380 and
                    number(values, "notify") == base + 0x55370, "unexpected camera child methods")
            current = (number(values, "child"), number(values, "raw_joint"))
            require(current[0] != 0 and child in (None, current), "camera child changed")
            child = current
            child_snapshots += 1
            continue
        if tag == "SCENE":
            phase = number(values, "phase", 10)
            if active is not None and phase == 1:
                require(number(values, "part", 10) == active["part"], "scene part mismatch")
                require(number(values, "scene") == active["scene"], "scene changed during prepass")
                require(stage in (2, 3, 4) and snapshots == stage - 2, "scene snapshot order")
                snapshots += 1
                if before is None:
                    before = values
                require(before == values, "scene changed during mesh notifications")
                at_query = values
            elif cpt is not None and phase == 2:
                require(cpt_state is None, "duplicate CPT scene snapshot")
                require(number(values, "scene") == rows[-1]["scene"], "CPT scene mismatch")
                cpt_state = number(values, "state")
            continue
        if tag == "AE10" and number(values, "phase", 10) == 2:
            require(len(rows) == len(NODES) and active is None, "late notification inside prepass")
            require(number(values, "mesh") == rows[-1]["mesh"], "late notification mesh mismatch")
            continue
        if tag == "STATE_IN":
            require(len(rows) == len(NODES) and active is None and writer is None, "unexpected state writer")
            require(number(values, "scene") == rows[-1]["scene"], "state writer scene mismatch")
            writer = values
        elif tag == "STATE_OUT":
            require(writer is not None and state_after is None, "unexpected state return")
            require(number(values, "scene") == number(writer, "scene"), "state return scene mismatch")
            require(number(values, "tid") == number(writer, "tid"), "state return thread mismatch")
            state_after = number(values, "value")
            require(state_after == number(writer, "new"), "state write result differs from request")
        elif tag == "FIRST_CPT":
            require(state_after is not None and cpt is None, "unexpected first CPT observation")
            require(number(values, "mesh") == number(values, "receiver") == rows[-1]["mesh"], "CPT receiver mismatch")
            require(number(values, "selector", 10) == 0, "CPT selector differs from mode 0")
            delta = number(values, "cpt_caller") - number(values, "getter_caller")
            require(delta == 0x23608 - 0x1B5BD, "CPT caller pair mismatch")
            cpt = number(values, "node", 10)
        elif tag == "DONE":
            require(done is None and active is None and cpt_state is not None, "unexpected completion")
            require(number(values, "prepasses", 10) == len(rows) == len(NODES), "prepass count mismatch")
            require(number(values, "queries", 10) == len(rows), "QI count mismatch")
            require(number(values, "state_writes", 10) == 1, "state write count mismatch")
            require(number(values, "outstanding", 10) == 0, "capture has pending callbacks")
            done = values
        elif tag in STAGES:
            require(done is None and tag == STAGES[stage], f"expected {STAGES[stage]}, got {tag}")
            part = number(values, "part", 10)
            if tag == "IN":
                require(part == len(rows) + 1 <= len(NODES), "part sequence mismatch")
                require(number(values, "nodes", 10) == NODES[part - 1], "node count mismatch")
                active = {key: number(values, key) for key in ("mesh", "scene", "caller", "phase_dirty", "world_dirty")}
                if rows:
                    require(active["mesh"] == rows[-1]["mesh"], "mesh changed between parts")
                    require(active["scene"] == rows[-1]["scene"], "scene changed between parts")
                active.update(part=part, nodes=NODES[part - 1], bounds_dirty_before=number(values, "dirty"))
                before = at_query = None
                snapshots = child_snapshots = 0
            require(active is not None and part == active["part"], "wrong part in prepass stage")
            if tag in ("IN", "QUERY_OUT", "OUT"):
                prefix = {"IN": "in", "QUERY_OUT": "qi", "OUT": "out"}[tag]
                active.update({f"{prefix}_{field}": number(values, field) for field in ("cw", "sw", "tw", "mxcsr")})
            if tag in ("ROOT_IN", "ROOT_OUT"):
                temporal = "before" if tag == "ROOT_IN" else "after"
                active[f"scale_on_{temporal}"] = number(values, "scale_on")
                scale = values.get("scale", "").split(",")
                require(len(scale) == 3 and all(re.fullmatch(DWORD, word) for word in scale), "invalid scale words")
                active[f"scale_{temporal}"] = ",".join(scale).lower()
                _, active[f"root_{temporal}"] = words(16, active["mesh"] + 0x164)
            elif tag == "AE10":
                index = number(values, "index", 10)
                require(number(values, "phase", 10) == 1 and index == stage - 1, "wrong notification phase")
                require(number(values, "mesh") == active["mesh"], "notification mesh mismatch")
                kind = number(values, "kind", 10)
                require(kind == (4 if index == 1 else 5), "wrong notification kind")
                require(number(values, "selector") == 0xFFFFFFFF, "wrong notification selector")
                count = number(values, "changed", 10)
                require(count <= active["nodes"], "changed count above mesh node count")
                _, active[f"notify{kind}"] = words(count)
                for field in ("cw", "sw", "tw", "mxcsr"):
                    active[f"notify{kind}_{field}"] = number(values, field)
            elif tag == "QUERY_IN":
                require(before is not None and at_query is not None, "missing scene snapshot")
                require(number(values, "mesh") == active["mesh"], "query mesh mismatch")
                require(number(values, "scene") == active["scene"], "query scene mismatch")
                for source, target in (("outer", "qi_outer"), ("receiver", "qi_receiver"),
                                       ("dispatch", "qi_dispatch"), ("out", "qi_out")):
                    active[target] = number(values, source)
                count = number(before, "count", 10)
                require(snapshots == 3 and count in (0, 1) and child_snapshots == 3 * count,
                        "missing child observation")
                require(number(values, "dispatch") == modules.get("animesh", -1) + 0x1320,
                        "unexpected scene interface method")
                active.update(
                    child=child[0] if count else 0, raw_joint=child[1] if count else 0,
                    scene_outer=number(before, "outer"), local_iid17=number(before, "local_iid17"),
                    scene_before=number(before, "state"), scene_at_query=number(at_query, "state"),
                    children_before=number(before, "children"),
                    child_count_before=number(before, "count", 10),
                )
            elif tag == "QUERY_OUT":
                active.update(qi_eax=number(values, "eax"), qi_provider=number(values, "provider"))
            elif tag == "OUT":
                require(number(values, "mesh") == active["mesh"], "outgoing mesh mismatch")
                require(number(values, "notifications", 10) == 2, "missing notification pair")
                active.update(bounds_dirty_after=number(values, "dirty"), radius=number(values, "radius"))
            elif tag == "NODE_WORLD":
                last = number(values, "last", 10)
                require(number(values, "root", 10) == 0 and last == active["nodes"] - 1, "wrong node matrix indices")
                address, active["node0_world"] = words(16)
                _, active["last_node_world"] = words(16, address + last * 0x130)
                active["last_node"] = last
            stage += 1
            if stage == len(STAGES):
                rows.append(active)
                active = None
                stage = 0

    require(done is not None and writer is not None and state_after is not None, "incomplete capture")
    for row in rows:
        row.update(
            state_writer=number(writer, "caller"),
            state_before=number(writer, "old"),
            state_after=state_after,
            first_cpt_node=cpt,
            scene_state_at_cpt=cpt_state,
        )
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("tsv", type=Path)
    args = parser.parse_args()
    try:
        if args.log.resolve() == args.tsv.resolve() or (args.tsv.exists() and args.log.samefile(args.tsv)):
            raise ValueError("capture and output paths must differ")
        rows = parse(args.log)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    decimal = {"part", "nodes", "child_count_before", "last_node", "first_cpt_node"}
    with args.tsv.open("w", encoding="ascii", newline="") as stream:
        output = csv.DictWriter(stream, fieldnames=FIELDS, delimiter="\t", lineterminator="\n")
        output.writeheader()
        for row in rows:
            output.writerow({
                key: f"{value:08x}" if isinstance(value, int) and key not in decimal else value
                for key, value in row.items()
            })


if __name__ == "__main__":
    main()
