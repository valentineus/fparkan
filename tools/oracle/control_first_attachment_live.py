"""Convert one first Control body attachment to a numeric replay packet."""

import argparse
from pathlib import Path
import re

from animesh_node_live import FIELDS, FP, check, number, read, word
from control_pose_support_live import memory


STAGES = (
    "IN", "MATRIX", "EFFECTS", "KIND", "COPIED", "SCRATCH",
    "SUPPORT_POST", "KEY_POST", "EFFECT_POST", "DONE",
)
EFFECT_STAGES = ("FX_FIND_IN", "FX_FIND_OUT", "FX_SCENE", "FX_CREATE_IN", "FX_CREATE_OUT")
EXTENDED_STAGES = (*STAGES[:3], *(EFFECT_STAGES * 3), *STAGES[3:-2], "INITIAL_EFFECT_IN", *STAGES[-2:])
PUBLISH_STAGES = ("PUBLISH_IN", "PUBLISH_OUT")
COMPLETE_STAGES = (
    (*EXTENDED_STAGES[:-1], *PUBLISH_STAGES, "DONE"),
    (*EXTENDED_STAGES[:-1], "PUBLISH_NULL", "DONE"),
)
PRIMARY = re.compile(
    r"\bBODY_ACTIVATION_(" + "|".join((*STAGES, *EFFECT_STAGES, *PUBLISH_STAGES,
                                          "PUBLISH_NULL", "INITIAL_EFFECT_IN", "INITIAL_EFFECT_IMAGE",
                                          "IMAGES", "ABORT")) + r")\s+"
    r"(?=(?:owner|control|remap|effects|base)=[0-9a-f]+\b)"
)


def fields(line):
    items = FIELDS.findall(line)
    check(len(items) == len(dict(items)), "duplicate field in activation marker")
    return dict(items)


def section(body, tag):
    matches = re.findall(rf"\bBODY_ACTIVATION_{tag}\s+([^\n]*)", body)
    check(len(matches) == 1, f"expected one activation {tag} marker")
    return fields(matches[0])


def fp(body):
    snapshots = [match.groups() for line in body.splitlines() if (match := FP.fullmatch(line))]
    mxcsr = re.findall(r"\bmxcsr=([0-9a-f]{8})\s*$", body, re.M)
    check(len(snapshots) == len(mxcsr) == 1, "missing or repeated activation FP snapshot")
    return [int(value, 16) for value in (*snapshots[0], mxcsr[0])]


def providers(body, dump):
    owner = section(body, "PROVIDER")
    count, address = number(owner, "count"), word(owner, "base")
    check(count <= 64 and (count == 0 or address != 0), "wrong physical provider table")
    rows = [read(dump, address + i * 0x2c, 11) for i in range(count)]
    return address, rows


def scales(dump, owner, mesh):
    metrics = [read(dump, owner + at, 1)[0] for at in (0x590, 0x58c, 0x594)]
    return read(dump, owner + 0x53c, 4) + metrics + read(dump, mesh + 0x158, 3)


def devices(body, dump, control_base):
    table = section(body, "DEVICE_TABLE")
    count, base = number(table, "count"), word(table, "base")
    check(count == 6 and base != 0, "unexpected root device table")
    entries = re.findall(r"\bBODY_ACTIVATION_DEVICE\s+([^\n]*)", body)
    rows = []
    factory = {0x3cdf8: 5, 0x3c608: 19, 0x3c938: 9, 0x3ca20: 10, 0x3c648: 15, 0x3c528: 27}
    for index, line in enumerate(entries):
        values = fields(line)
        check(number(values, "row") == index, "device row order changed")
        address = word(values, "device")
        vtable = word(values, "vtable") - control_base
        check(vtable in factory, f"unrecognized root device vtable {vtable:#x}")
        tag = factory[vtable]
        rows.append((address, tag, read(dump, address + 0xc, 3)))
    check([tag for _, tag, _ in rows] == [5, 19, 9, 10, 15, 27], "unexpected physical root devices")
    return base, rows


def node_flags(body, owner):
    values = section(body, "FLAGS")
    check(word(values, "owner") == owner, "node flag owner changed")
    return [number(values, "nodes"), *(word(values, name) for name in (
        "flags5", "derived5", "flags12", "derived12",
    ))]


def timed(dump, owner):
    return read(dump, owner + 0xd8, 9)


def effect_rows(records, owner, tid, manager, device, scene, ids):
    entries = [(values, body) for tag, values, body in records if tag in EFFECT_STAGES]
    result = []
    for index, previous in enumerate(ids):
        seq = entries[index * 5:index * 5 + 5]
        for key, (values, _) in zip(EFFECT_STAGES, seq):
            check(word(values, "owner") == owner and word(values, "tid") == tid and
                  word(values, "device") == device and number(values, "index") == index,
                  f"tag-9 {key} identity changed")
        find, found, queried, create, created = [values for values, _ in seq]
        check(word(find, "manager") == word(create, "manager") == manager and manager != 0,
              "tag-9 call manager differs from IID13")
        check(word(find, "archive") == device + 0xdc and word(find, "name") == device + 0xfc,
              "tag-9 lookup did not pass the physical resource pair")
        resource = word(found, "eax")
        check(word(create, "id") == resource, "create did not receive the resource result")
        handler = word(queried, "eax")
        check(word(queried, "scene") == scene and word(queried, "field") == handler,
              "scene handler does not match the scene slot")
        check(word(create, "context") != 0 and word(create, "scene_handler") == handler and
              word(create, "reserved") == 0, "effect creation context differs")
        serial = ((0x2000_0000 + index if previous == 0xffffffff else previous) + 1) & 0xffffffff
        check(word(create, "serial") == word(created, "serial") == serial, "tag-9 serial differs")
        result.append(("FX_STEP", [resource, handler, serial, word(created, "eax"),
                                    *(value for _, body in seq for value in fp(body))]))
    return result


def ordered_rows(body, tag, count):
    matches = re.findall(rf"\bBODY_ACTIVATION_{tag}\s+([^\n]*)", body)
    rows = [fields(line) for line in matches]
    check([number(row, "row") for row in rows] == list(range(count)), f"incomplete {tag} rows")
    return rows


def timeline_rows(stage, body, dump, devices_before):
    bindings = section(body, "TIMELINE")
    count, capacity = number(bindings, "count"), number(bindings, "capacity")
    base = word(bindings, "bindings")
    check(count <= min(capacity, 64) and (count == 0 or base != 0), f"wrong {stage} binding table")
    rows = [(f"{stage}_TIMELINE", [base, count, capacity])]
    for index, binding in enumerate(ordered_rows(body, "BINDING", count)):
        address = base + index * 0x14
        written = read(dump, address, 5)
        check(word(binding, "addr") == address and word(binding, "descriptor") == written[0],
              f"wrong {stage} binding row {index}")
        rows.append((f"{stage}_BINDING", [index, *written]))

    physical = section(body, "PHYSICAL")
    count, capacity = number(physical, "count"), number(physical, "capacity")
    base = word(physical, "base")
    check(count == len(devices_before) <= capacity and base != 0, f"wrong {stage} physical devices")
    rows.append((f"{stage}_PHYSICAL", [base, count, capacity]))
    for index, track_table in enumerate(ordered_rows(body, "TRACKS", count)):
        device = word(track_table, "device")
        track_count, track_capacity = number(track_table, "count"), number(track_table, "capacity")
        track_base, descriptor = word(track_table, "tracks"), word(track_table, "descriptor")
        check(device == devices_before[index][0], f"different {stage} device at {index}")
        check(track_count <= min(track_capacity, 64) and (track_count == 0 or track_base != 0),
              f"wrong {stage} track count for device {index}")
        device_words = read(dump, device, 0x15)
        check(device_words[7:11] == [track_base, track_count, track_capacity, word(track_table, "binding")]
              and device_words[0x12] == descriptor, f"wrong {stage} track header for device {index}")
        rows.append((f"{stage}_DEVICE", [index, *device_words]))
        if descriptor:
            rows.append((f"{stage}_DESCRIPTOR", [index, *read(dump, descriptor, 0x2c)]))
        for track in range(track_count):
            rows.append((f"{stage}_TRACK", [index, track, *read(dump, track_base + track * 0x14, 5)]))
    return rows


def effect_state_rows(stage, body, dump, owner, mesh, manager):
    nodes = section(body, "EFFECT_MESH")
    base, count = word(nodes, "nodes"), number(nodes, "count")
    check(base != 0 and count == 16, f"wrong {stage} mesh extent")
    check(word(section(body, "EFFECT_MANAGER"), "manager") == manager != 0, f"wrong {stage} effect manager")
    ngi = section(body, "NGI")
    check(word(ngi, "base") != 0, f"missing {stage} Ngi32 mapping")
    rows = [
        (f"{stage}_FP", fp(body)),
        (f"{stage}_CELL", [word(ngi, "base"), word(ngi, "cell")]),
        (f"{stage}_ACTIVE", read(dump, owner + 0x100, 40)),
        (f"{stage}_POSE", read(dump, owner + 0x264, 48)),
        (f"{stage}_MESH", read(dump, mesh + 0x164, 16) + read(dump, mesh + 0x1e4, 8)),
        (f"{stage}_FX_MANAGER", read(dump, manager + 0x44, 0x13)),
    ]
    for index, node in enumerate(ordered_rows(body, "EFFECT_NODE", count)):
        address = base + index * 0x130
        check(word(node, "addr") == address, f"wrong {stage} mesh node {index}")
        rows.append((f"{stage}_NODE", [index, *read(dump, address + 0x14, 1),
                                      *read(dump, address + 0x20, 0x30), *read(dump, address + 0x100, 8)]))
    return rows


def publication_rows(records, control_base, active_mask):
    pub = [(tag, values, body) for tag, values, body in records if tag.startswith("PUBLISH_")]
    if len(pub) == 1:
        _, values, body = pub[0]
        check(word(values, "eip") == control_base + 0x319b7 and word(values, "mask") == active_mask,
              "incorrect null publication edge")
        return [("PUBLISH_NULL", [active_mask, *fp(body)])]
    (_, before, in_body), (_, after, out_body) = pub
    receiver = word(before, "receiver")
    check(receiver != 0 and word(after, "receiver") == receiver,
          "publication receiver changed across the callback")
    check(word(before, "eip") == control_base + 0x319c5 and word(after, "eip") == control_base + 0x319c8,
          "incorrect publication instruction boundaries")
    check(word(before, "mask") == active_mask and word(before, "vtable") != 0 and word(before, "handler") != 0,
          "invalid publication input")
    return [("PUBLISH_IN", [receiver, word(before, "vtable"), word(before, "handler"), active_mask, *fp(in_body)]),
            ("PUBLISH_OUT", [word(after, "eax"), word(after, "current"), word(after, "mask"), *fp(out_body)])]


def effect_callback_rows(source, main_rows):
    primary_names = ("PREPASS_IN", "IN", "MATRIX", "INITIAL_EFFECT_IN", "EFFECT_OWNER_FIELDS",
                     "INITIAL_EFFECT_IMAGE", "INITIAL_ROW", "INITIAL_LOOKUP_IN", "INITIAL_LOOKUP_OUT",
                     "INITIAL_CREATE_IN", "INITIAL_CREATE_OUT", "INITIAL_INSTANCE", "INITIAL_SCALE",
                     "INITIAL_POSITION", "INITIAL_MATRIX", "INITIAL_TRANSFORM_OUT", "EFFECT_POST",
                     "PUBLISH_IN", "PUBLISH_OUT", "COLLISION_FLAGS", "DONE")
    pattern = re.compile(r"\bBODY_ACTIVATION_(" + "|".join(primary_names) + r")\s+"
                         r"(?=(?:owner|mesh|base|row|receiver)=[0-9a-f]+\b)")
    matches = list(pattern.finditer(source))
    records = []
    for index, match in enumerate(matches):
        end = matches[index + 1].start() if index + 1 < len(matches) else len(source)
        header, _, body = source[match.end():end].partition("\n")
        records.append((match[1], fields(header), body))

    def coordinate(name):
        indices = [index for index, record in enumerate(records) if record[0] == name]
        check(len(indices) == 1, f"expected one detailed {name} boundary")
        return indices[0]

    def logged_cell(body):
        state = section(body, "NGI")
        return word(state, "base"), word(state, "cell")

    prepass = [record for record in records if record[0] == "PREPASS_IN"]
    _, entry, entry_body = records[coordinate("IN")]
    prepass = [(values, body) for _, values, body in prepass if all(
        word(values, name) == word(entry, name) for name in ("mesh", "scene", "tid"))]
    check(len(prepass) == 1, "no unique chassis prepass for the activation owner")
    pre, pre_body = prepass[0]
    check(number(pre, "type") == 4 and number(pre, "nodes") == 16 and number(pre, "parts") == 1,
          "unexpected chassis prepass inputs")
    pre_base, pre_cell = logged_cell(pre_body)
    entry_base, entry_cell = logged_cell(entry_body)
    check(pre_base != 0 and pre_base == entry_base, "normalization owner changed")
    out = [("PREPASS_INPUT", [*fp(pre_body), pre_cell]), ("ACTIVATION_INPUT", [*fp(entry_body), entry_cell])]

    owner_states = [index for index, row in enumerate(records) if row[0] == "EFFECT_OWNER_FIELDS"]
    check(len(owner_states) == 2, "expected before and after owner effect fields")
    owner_start, owner_end = owner_states
    lookup_start, effect_end = coordinate("INITIAL_EFFECT_IMAGE"), coordinate("EFFECT_POST")
    check(coordinate("INITIAL_EFFECT_IN") < owner_start < lookup_start < effect_end < owner_end,
          "effect owner samples are out of order")
    owner = word(entry, "owner")
    manager = word(entry, "manager")
    control_base = word(records[coordinate("PUBLISH_IN")][1], "eip") - 0x319c5
    for index, label, address in ((owner_start, "BEFORE", 0x2800), (owner_end, "AFTER", 0x3199c)):
        _, values, body = records[index]
        check(word(values, "owner") == owner and word(values, "eip") == control_base + address,
              "effect owner fields use a different frame")
        conditions = read(memory(body), owner + 0x378, 4)
        check(conditions[3] >> 24 == word(values, "condition15"), "condition byte differs from raw state")
        out.append((f"EFFECT_OWNER_{label}", [word(values, "scene_mode"), word(values, "counter"), *conditions]))

    group_fields = section(records[coordinate("INITIAL_EFFECT_IN")][2], "INITIAL_GROUP")
    group_base = word(group_fields, "rows")
    serial_high = word(group_fields, "resource_context") << 16
    authored = [values for tag, values in main_rows if tag == "INITIAL_FX_ROW"]
    check(number(group_fields, "count") == len(authored) == 8, "unexpected chassis effect count")
    initial_count = read(memory(records[owner_start][2]), manager + 0x4c, 1)[0]
    check(word(records[lookup_start][1], "base") != 0, "missing Effect.dll mapping")
    details = records[lookup_start + 1:effect_end]
    starts = [i for i, record in enumerate(details) if record[0] == "INITIAL_ROW"]
    check(len(starts) == len(authored) and starts[0] == 0, "incomplete effect dispatch rows")
    for row, authored_words in enumerate(authored):
        begin, end = starts[row], starts[row + 1] if row + 1 < len(starts) else len(details)
        events = details[begin:end]
        prefix = ("INITIAL_ROW", "INITIAL_LOOKUP_IN", "INITIAL_LOOKUP_OUT", "INITIAL_CREATE_IN",
                  "INITIAL_CREATE_OUT", "INITIAL_INSTANCE")
        op = authored_words[3]
        commands = ("INITIAL_SCALE", "INITIAL_POSITION") if op == 3 else ("INITIAL_MATRIX",)
        check(op in (3, 4) and tuple(tag for tag, _, _ in events) == (*prefix, *commands, "INITIAL_TRANSFORM_OUT"),
              f"effect row {row} missing a call or return")
        check(all(number(values, "row") == row for _, values, _ in events), "effect event row index changed")
        (_, dispatch, dispatch_body), (_, lookup, lookup_body), (_, found, found_body), (
            _, create, create_body), (_, created, created_header), (_, instance, instance_body) = events[:6]
        expected_row = group_base + 4 + row * 100
        serial = (serial_high | authored_words[7]) & 0xffffffff
        check(word(dispatch, "owner") == owner and word(dispatch, "tid") == word(entry, "tid") and
              word(dispatch, "addr") == expected_row and number(dispatch, "opcode") == op and
              word(dispatch, "serial_low") == authored_words[7], f"incorrect effect dispatch row {row}")
        check(word(lookup, "manager") == word(create, "manager") == word(created, "manager") == manager and
              word(lookup, "archive") == expected_row + 0x24 and word(lookup, "name") == expected_row + 0x44,
              f"incorrect effect ABI at row {row}")
        lookup_ret, create_ret = ((0x298b, 0x29f1) if op == 3 else (0x2aa6, 0x2b1e))
        check(word(lookup, "caller") == word(found, "eip") == control_base + lookup_ret and
              word(create, "caller") == word(created, "eip") == control_base + create_ret,
              f"effect call and return differ at row {row}")
        resource = word(found, "eax")
        check(word(create, "res") == resource and word(create, "serial") == serial and
              number(created, "count") == initial_count + row + 1 and word(created, "eax") != 0,
              f"wrong effect create result for row {row}")
        context = read(memory(create_body), word(create, "context"), 2)
        out.extend([
            ("EFFECT_DISPATCH", [row, op, serial, *fp(dispatch_body)]),
            ("EFFECT_LOOKUP", [row, resource, *fp(lookup_body), *fp(found_body)]),
            ("EFFECT_CREATE", [row, resource, serial, word(create, "time"), *context,
                               *fp(create_body), *fp(created_header + instance_body)]),
        ])
        instance_address = word(instance, "addr")
        instance_dump = memory(instance_body)
        check(instance_address != 0, f"null created instance for row {row}")
        out.append(("EFFECT_INSTANCE", [row, *read(instance_dump, instance_address + 8, 0x12),
                                        *read(instance_dump, instance_address + 0x124, 0xa)]))

        (*calls, (_, transform, transform_body)) = events[6:]
        for tag, values, body in calls:
            check(word(values, "manager") == manager and word(values, "serial") == serial,
                  f"wrong transform identity at row {row}")
            call_address, size = {"INITIAL_SCALE": (0x2a77, 3), "INITIAL_POSITION": (0x2a88, 3),
                                  "INITIAL_MATRIX": (0x2e09, 16)}[tag]
            check(word(values, "caller") == control_base + call_address, f"unexpected transform call at row {row}")
            arguments = read(memory(body), word(values, "value"), size)
            parameters = [row, serial]
            if tag != "INITIAL_SCALE":
                selector = number(values, "selector")
                check(selector == 1, "unexpected transform selector")
                parameters.append(selector)
            out.append(("EFFECT_" + tag.removeprefix("INITIAL_"), [*parameters, *arguments, *fp(body)]))
        check(word(transform, "eip") == word(calls[-1][1], "caller") and
              word(transform, "instance") == instance_address, f"wrong transform return at row {row}")
        dump = memory(transform_body)
        out.append(("EFFECT_TRANSFORM", [row, *fp(transform_body), logged_cell(transform_body)[1],
                                         *read(dump, instance_address + 0x20, 0x1c),
                                         *read(dump, instance_address + 0xa4, 0x20)]))

    collision = [values for tag, values, _ in records if tag == "COLLISION_FLAGS"]
    _, published, _ = records[coordinate("PUBLISH_OUT")]
    check([word(fields, "eip") for fields in collision] == [control_base + 0x319c5, control_base + 0x319c8] and
          all(word(fields, "receiver") == word(published, "receiver") for fields in collision),
          "incomplete collision receiver flag samples")
    before, after = [word(values, "field") for values in collision]
    check(after == word(published, "eax"), "published collision field differs from EAX")
    out.append(("COLLISION_FLAGS", [word(published, "mask"), before, after]))
    return out


def extract(source, boundaries=None):
    matches = list(PRIMARY.finditer(source))
    image = None
    records = []
    nested_effects_seen = False
    for i, match in enumerate(matches):
        end = matches[i + 1].start() if i + 1 < len(matches) else len(source)
        header, _, body = source[match.end():end].partition("\n")
        tag, values = match[1], fields(header)
        if tag == "IMAGES":
            check(not records, "module mapping changed during the selected activation")
            image = tuple(word(values, module) for module in ("control", "mesh", "world"))
        elif tag == "INITIAL_EFFECT_IMAGE":
            # The per-row observer has its own FP and memory samples.
            # Do not include those in the single entry/return snapshot of 0x2800.
            check(not nested_effects_seen and records and records[-1][0] == "INITIAL_EFFECT_IN",
                  "repeated or misplaced effect observer")
            nested_effects_seen = True
        else:
            records.append((tag, values, body))
    events = tuple(tag for tag, _, _ in records)
    check(events in (STAGES, EXTENDED_STAGES, *COMPLETE_STAGES), "activation is missing, out of order, or incomplete")
    complete = events in COMPLETE_STAGES
    check(boundaries is None or complete, "capture stops before flag publication")
    check(image is not None and all(image), "activation module bases were unavailable")
    control_base, _, world_base = image
    common_records = [(tag, values, body) for tag, values, body in records if tag in STAGES]
    start, matrix, effects, kind, copied, scratch, support, key, fx, done = [
        (values, body) for _, values, body in common_records
    ]
    entry, entry_body = start
    owner, mesh, tid, scene, sp, source_table = (
        word(entry, name) for name in ("owner", "mesh", "tid", "scene", "sp", "source")
    )
    check(all((owner, mesh, tid, scene, sp, source_table)), "null activation identity")
    check(number(entry, "count") == 16 and word(entry, "mask") == 0x850c7, "unexpected root actor")
    stamp = word(entry, "stamp")
    check(stamp != 0 and stamp == word(entry, "game"), "entry stamp is not the game clock")
    check(word(entry, "world_ret") - world_base in (0x7e71, 0x80ac), "unexpected event-4 caller")
    for tag, values, body in records[:-1]:
        check(word(values, "owner") == owner and word(values, "tid") == tid, f"identity changed at {tag}")
        if tag in ("COPIED", "SUPPORT_POST", "KEY_POST", "EFFECT_POST", "PUBLISH_NULL", *PUBLISH_STAGES):
            check(word(values, "sp") == sp, f"stack frame changed at {tag}")
    check(word(done[0], "owner") == owner and word(done[0], "mesh") == mesh, "different completion owner")
    check(number(done[0], "effects") == number(done[0], "scratch") == 1, "wrong completion counts")

    initial_dump = memory(entry_body)
    initial_queue = section(entry_body, "INITIAL_QUEUE")
    check(word(initial_queue, "owner") == owner, "initial history owner changed")
    check(all(word(initial_queue, name) == 0 for name in ("selected", "data", "len", "cap")), "history was already active")
    pre_clock = timed(initial_dump, owner)
    check(pre_clock[3] == 0, "entry E4 must be zero")

    selected, matrix_body = matrix
    address = word(selected, "selected")
    check(word(selected, "scene") == scene and address == word(selected, "expected") == scene + 0x778, "selector 2 returned a different matrix")
    pose = read(memory(matrix_body), address, 16)

    device, effect_body = effects
    secondary, _ = kind
    check(word(device, "caller") == word(secondary, "caller") == control_base + 0x2dc3e, "unexpected device callback caller")
    manager = word(device, "manager")
    check(manager == word(entry, "manager"), "tag 9 manager differs from owner IID13")
    first_device, second_device = word(device, "device"), word(secondary, "device")
    check(first_device != 0 and second_device != 0 and first_device != second_device, "invalid device identities")
    effect_dump = memory(effect_body)
    names = read(effect_dump, first_device + 0xdc, 16)
    effect_ids = read(effect_dump, first_device + 0xcc, 3)
    new_kind, old_latch = word(secondary, "kind"), word(secondary, "old")

    commit, copy_body = copied
    check(word(commit, "mesh") == mesh and word(commit, "source") == source_table, "copy source changed")
    check(word(commit, "bl") == 1 and word(commit, "selected") == 0, "not the first selected state")
    check(word(commit, "game") == stamp, "game clock changed within the attachment")
    copy_dump = memory(copy_body)
    first = read(copy_dump, source_table, 40)
    active = read(copy_dump, owner + 0x100, 40)
    check(first == active and first[1] == 0x850c7, "active 40-word copy differs from its source")
    check(first[39] != 0 and first[39] == word(commit, "alias"), "contact table was not aliased")
    check(read(copy_dump, owner + 0x264, 48) == pose * 3, "owner did not copy all three scene matrices")
    queue = section(copy_body, "QUEUE")
    check(word(queue, "owner") == owner and number(queue, "len") == 1 and number(queue, "cap") == 8, "incorrect first history allocation")
    check(read(copy_dump, word(queue, "data"), 1) == [0], "wrong first history index")
    after_devices = section(copy_body, "DEVICES_POST")
    check(word(after_devices, "tag9") == first_device and word(after_devices, "tag15") == second_device, "copied device identities do not match")
    check(word(after_devices, "manager") == manager, "tag 9 did not retain owner manager")
    check(word(after_devices, "latch") == (1 if new_kind == 3 else old_latch), "tag 15 latch differs")
    post_clock = timed(copy_dump, owner)
    check(post_clock[3] == post_clock[4] == post_clock[5] == word(commit, "clock_arg"), "clock backdate outputs differ")
    pre_base, pre_provider = providers(entry_body, initial_dump)
    post_base, post_provider = providers(copy_body, copy_dump)
    check(pre_base == post_base and len(pre_provider) == len(post_provider), "provider backing changed during scale update")
    for before, after in zip(pre_provider, post_provider):
        check(before[:2] == after[:2] and before[4:] == after[4:], "unscaled provider words changed")
    pre_table, pre_devices = devices(entry_body, initial_dump, control_base)
    post_table, post_devices = devices(copy_body, copy_dump, control_base)
    check(pre_table == post_table, "physical device table moved")
    check([row[:2] for row in pre_devices] == [row[:2] for row in post_devices], "physical device identity changed")
    check(pre_devices[2][0] == first_device and pre_devices[4][0] == second_device, "callback did not use physical device rows")

    local, scratch_body = scratch
    check(word(local, "sp") + 0xe4 == sp and word(local, "return") == control_base + 0x1a07f, "wrong support scratch frame")
    local_source = word(local, "source")
    check(local_source == sp - 0x78, "wrong scratch-record address")
    local_words = read(memory(scratch_body), local_source, 23)
    check(word(local, "scratch28") == local_source + 0x28 and word(local, "scratch54") == local_source + 0x54, "wrong scratch word sources")
    support_result, support_body = support
    refs = word(support_result, "refs")
    check(word(local, "dest") != 0 and number(support_result, "scratch") == 1, "missing first reference destination")
    check(number(support_result, "len") == 2 and number(support_result, "cap") >= 2, "wrong result reference extent")
    result = read(memory(support_body), refs, 46)
    # The second insertion can move the allocation. Compare the saved first
    # record in the final backing, excluding the byte never copied by 0x1b6a0.
    check(result[:22] == local_words[:22] and result[22] & 0xffffff == local_words[22] & 0xffffff,
          "first reference did not preserve the captured source record")
    check(result[22] >> 24 == word(local, "pad"), "reference padding changed")

    rows = [
        ("STAMP", [stamp, word(commit, "clock_arg")]),
        ("CLOCK_IN", pre_clock), ("CLOCK_COPY", post_clock),
        ("MATRIX_META", [int(word(selected, "parent") != 0), word(selected, "joint"), word(selected, "ready")]),
        ("MATRIX", pose), ("ACTIVE", active[:39]),
        ("MESH_WORLD_IN", read(initial_dump, mesh + 0x164, 16)),
        ("MESH_WORLD_COPY", read(copy_dump, mesh + 0x164, 16)),
        ("MESH_PHASE_IN", read(initial_dump, mesh + 0x1e4, 8)),
        ("MESH_PHASE_COPY", read(copy_dump, mesh + 0x1e4, 8)),
        ("EFFECT_MANAGER", [int(word(device, "previous") != 0), int(manager != 0), *effect_ids]),
        ("EFFECT_NAMES", names), ("KIND", [new_kind, old_latch, word(after_devices, "latch")]),
        ("SCALE_IN", scales(initial_dump, owner, mesh)), ("SCALE_COPY", scales(copy_dump, owner, mesh)),
        ("SCRATCH", [*local_words[10:16], local_words[21], word(local, "pad")]),
        ("REFERENCES", result),
    ]
    for before, after in zip(pre_provider, post_provider):
        rows.append(("PROVIDER", before[2:4] + after[2:4]))
    for (_, tag, before), (_, _, after) in zip(pre_devices, post_devices):
        rows.append(("DEVICE_CLOCK", [tag, *before, *after]))
    for tag, _, body in common_records[:-1]:
        rows.append(("FP_" + tag, fp(body)))
        if tag in ("COPIED", "SUPPORT_POST", "KEY_POST", "EFFECT_POST"):
            rows.append(("FLAGS_" + tag, node_flags(body, owner)))
        if tag in ("SUPPORT_POST", "KEY_POST", "EFFECT_POST"):
            rows.append(("CLOCK_" + tag, timed(memory(body), owner)))
    if events != STAGES:
        initial = section(entry_body, "INITIAL_BODY")
        check(word(initial, "owner") == owner and word(initial, "mode") == 4, "wrong initial body owner")
        rows.append(("INITIAL_OWNER", [word(initial, "mode"), word(initial, "matrix_residue"),
                                       *read(initial_dump, owner + 0x618, 1), *read(initial_dump, owner + 0x65c, 1),
                                       *read(initial_dump, owner + 0xd0, 12), *read(initial_dump, owner + 0x100, 0x99)]))
        rows.append(("INITIAL_SUPPORT", read(initial_dump, owner + 0x98, 0xe)))
        rows += effect_rows(records, owner, tid, manager, first_device, scene, effect_ids)
        [(effect_in, effect_in_body)] = [(v, b) for tag, v, b in records if tag == "INITIAL_EFFECT_IN"]
        check(word(effect_in, "sp") + 8 == sp and word(effect_in, "caller") == control_base + 0x3199c,
              "wrong initial-effect frame")
        group = number(effect_in, "group")
        check(group == word(effect_in, "owner_group") and group < number(effect_in, "count") and
              word(effect_in, "manager") == manager, "wrong initial-effect input")
        group_info = section(effect_in_body, "INITIAL_GROUP")
        count = number(group_info, "count")
        check(count <= 16 and word(group_info, "rows") != 0, "invalid initial-effect group")
        fx_dump = memory(effect_in_body)
        rows.append(("INITIAL_FX", [group, count, word(fx[0], "eax"), *fp(effect_in_body)]))
        for index in range(count):
            rows.append(("INITIAL_FX_ROW", read(fx_dump, word(group_info, "rows") + 4 + index * 100, 25)))
        if complete:
            observed = []
            for stage, body in (("SUPPORT", support_body), ("KEY", key[1]),
                                ("EFFECT_IN", effect_in_body), ("EFFECT_OUT", fx[1])):
                dump = memory(body)
                observed += timeline_rows(stage, body, dump, pre_devices)
                if stage in ("EFFECT_IN", "EFFECT_OUT"):
                    observed += effect_state_rows(stage, body, dump, owner, mesh, manager)
            mask = read(memory(fx[1]), owner + 0x104, 1)[0]
            observed += publication_rows(records, control_base, mask)
            if boundaries is not None:
                boundaries.extend(observed)
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--boundary-output", type=Path, help="write detailed timeline, effect and publication rows")
    parser.add_argument("--effects-output", type=Path, help="write observed first prepass and per-effect callbacks")
    args = parser.parse_args()
    try:
        boundaries = [] if args.boundary_output is not None else None
        paths = [path for path in (args.capture, args.output, args.boundary_output, args.effects_output)
                 if path is not None]
        for index, first in enumerate(paths):
            for second in paths[index + 1:]:
                check(first.resolve() != second.resolve() and
                      not (first.exists() and second.exists() and first.samefile(second)),
                      "capture and output paths must differ")
        source = args.capture.read_text(encoding="utf-8-sig")
        rows = extract(source, boundaries)
        effects = effect_callback_rows(source, rows) if args.effects_output is not None else None
        for path, packet in ((args.output, rows), (args.boundary_output, boundaries), (args.effects_output, effects)):
            if path is not None:
                path.write_text(
                    "".join(name + "\t" + "\t".join(f"{value:08x}" for value in values) + "\n"
                            for name, values in packet), encoding="ascii",
                )
    except (OSError, KeyError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
