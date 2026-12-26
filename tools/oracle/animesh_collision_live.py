"""Normalize the first AutoDemo building ray captured after the landscape hit."""

import argparse
from decimal import Decimal
from fractions import Fraction
from pathlib import Path
import re


DWORDS = re.compile(r"^([0-9a-f]{8}) +((?:[0-9a-f]{8} *)+)$", re.IGNORECASE)
FLOAT_WORD = re.compile(r"st([0-7])=\s*([+-]?\d+\.\d+[eE][+-]\d+)")
FPU_FIELDS = re.compile(
    r"fpcw=([0-9a-f]{4}):.*fpsw=([0-9a-f]{4}):.*fptw=([0-9a-f]{4})",
    re.IGNORECASE,
)


def entry(lines, marker):
    matches = [index for index, line in enumerate(lines) if line.startswith(marker)]
    if len(matches) != 1:
        raise ValueError(f"expected one {marker!r}, found {len(matches)}")
    return matches[0]


def named(line):
    fields = {}
    for name_value in line.split()[1:]:
        name, value = name_value.split("=")
        if name in fields or not re.fullmatch(r"[0-9a-f]{1,8}", value):
            raise ValueError(f"invalid field in {line!r}")
        fields[name] = int(value, 16)
    return fields


def dwords(lines):
    output = []
    for line in lines:
        match = DWORDS.fullmatch(line)
        if match:
            base = int(match.group(1), 16)
            output.extend(
                (base + 4 * index, int(word, 16))
                for index, word in enumerate(match.group(2).split())
            )
    return output


def block(data, start, count):
    expected = [start + 4 * index for index in range(count)]
    if [address for address, _ in data] != expected:
        raise ValueError(f"expected {count} contiguous DWORDs at {start:08x}")
    return [value for _, value in data]


def extended_bits(value):
    """Round a positive finite rational to a normal x87 extended value."""
    numerator = value.numerator
    denominator = value.denominator
    exponent = numerator.bit_length() - denominator.bit_length()
    if value < Fraction(2) ** exponent:
        exponent -= 1
    numerator <<= max(63 - exponent, 0)
    denominator <<= max(exponent - 63, 0)
    mantissa, remainder = divmod(numerator, denominator)
    if remainder * 2 > denominator or (remainder * 2 == denominator and mantissa & 1):
        mantissa += 1
    if mantissa == 1 << 64:
        mantissa >>= 1
        exponent += 1
    biased = exponent + 16383
    if not (0 < biased < 0x7fff and 1 << 63 <= mantissa < 1 << 64):
        raise ValueError("decimal value outside normal finite x87 evidence")
    return mantissa, biased


def extended_word(text):
    decimal = Decimal(text)
    sign = int(decimal.is_signed()) << 15
    if decimal.is_zero():
        return (bytes(8) + sign.to_bytes(2, "little")).hex()
    magnitude = abs(Fraction(decimal))
    decimal_unit = Fraction(10) ** decimal.as_tuple().exponent
    if magnitude <= decimal_unit:
        raise ValueError(f"insufficient precision in x87 value {text}")
    centre = extended_bits(magnitude)
    if any(
        extended_bits(endpoint) != centre
        for endpoint in (magnitude - decimal_unit, magnitude + decimal_unit)
    ):
        raise ValueError(f"ambiguous x87 decimal value {text}")
    mantissa, exponent = centre
    return (mantissa.to_bytes(8, "little") + (exponent | sign).to_bytes(2, "little")).hex()


def fpu(lines):
    headers = [match for line in lines if (match := FPU_FIELDS.search(line))]
    values = [(int(slot), extended_word(word)) for line in lines for slot, word in FLOAT_WORD.findall(line)]
    if len(headers) != 1 or [slot for slot, _ in values] != list(range(8)):
        raise ValueError("expected a single x87 state with all eight ST slots")
    return [*map(lambda word: int(word, 16), headers[0].groups()), *(word for _, word in values)]


def parse(text):
    lines = text.splitlines()
    if re.search(r"Syntax error in |Unable to read memory|Couldn't resolve error", text):
        raise ValueError("debugger reported a capture error")
    markers = [
        "GROUND_BEGIN ", "PROVIDER_IN seq=1 ", "PROVIDER_OUT seq=1 ", "PROVIDER_IN seq=2 ",
        "PROVIDER_DELEGATE ", "MESH_IN ", "MESH_INIT_FIELDS ", "MESH_BACKEND ", "MESH_AFTER_POSE ",
        "MESH_SCAN_OUT ", "PROVIDER_OUT seq=2 ", "MESH_PROVIDER_OUT ", "GROUND_DONE ",
    ]
    positions = [entry(lines, mark) for mark in markers]
    if positions != sorted(positions) or lines.count("quit:") != 1:
        raise ValueError("capture records are out of order or lack debugger exit")
    scope = {
        marker: (named(lines[start]), lines[start + 1 : end])
        for marker, start, end in zip(markers, positions, positions[1:] + [len(lines)])
    }
    begin, _ = scope["GROUND_BEGIN "]
    first, _ = scope["PROVIDER_IN seq=1 "]
    first_out, _ = scope["PROVIDER_OUT seq=1 "]
    provider, incoming = scope["PROVIDER_IN seq=2 "]
    delegated, nested = scope["PROVIDER_DELEGATE "]
    mesh, state_in = scope["MESH_IN "]
    init, _ = scope["MESH_INIT_FIELDS "]
    backend, modules = scope["MESH_BACKEND "]
    pose, before = scope["MESH_AFTER_POSE "]
    scan, after = scope["MESH_SCAN_OUT "]
    returned, outgoing = scope["PROVIDER_OUT seq=2 "]
    state, state_out = scope["MESH_PROVIDER_OUT "]
    finished, _ = scope["GROUND_DONE "]

    terrain = begin["terrain"]
    ani = begin["ani"]
    base = mesh["base"]
    matching = (
        all(first[key] == first_out[key] for key in ("scene", "provider", "hit"))
        and first["ray_slot"] == terrain + 0x14b20 and first_out["eax"] == 1
        and all(provider[key] == returned[key] for key in ("scene", "provider", "hit"))
        and provider["scene_vmt"] == terrain + 0x6551c
        and provider["class_fn"] == terrain + 0x33ae0
        and provider["provider"] == provider["scene"] + 0x10
        and provider["provider_vmt"] == terrain + 0x6546c
        and provider["ray_slot"] == terrain + 0x33170
        and delegated["receiver"] == base + 4 and delegated["vmt"] == ani + 0x2053c
        and delegated["slot"] == ani + 0x13fe0
        and provider["mode"] == delegated["mode"] == pose["mode"] == scan["mode"] == begin["mode"]
        and mesh["root"] == base + 0x164 and mesh["base"] == pose["base"] == state["base"]
        and returned["eax"] == scan["eax"] and finished["out"] == begin["out"]
        and finished["providers"] == 2 and finished["eax"] == 1
    )
    if not matching:
        raise ValueError("ground, provider and AniMesh receivers disagree")

    ngi = re.findall(r"^([0-9a-f]{8}) +[0-9a-f]{8} +NGI32\s", "\n".join(modules), re.MULTILINE)
    if len(ngi) != 2 or ngi[0] != ngi[1]:
        raise ValueError("unpaired Ngi module addresses")
    ngi_base = int(ngi[0], 16)
    if backend["table"] != ngi_base + 0x3a058:
        raise ValueError("unexpected FastProc table")

    args = dwords(incoming)
    if len(args) != 20 or dwords(nested) != args:
        raise ValueError("provider and delegated inputs disagree")
    origin = block(args[:3], args[0][0], 3)
    filter_words = block(args[3:11], scan["filter"], 8)
    hit_before = block(args[11:], provider["hit"], 9)
    hit_after = block(dwords(outgoing), returned["hit"], 9)
    if hit_before != hit_after or returned["eax"] != 0:
        raise ValueError("expected the first building miss with an untouched candidate")
    pre_fpu = fpu(before)
    post_fpu = fpu(after)
    if fpu(nested) != pre_fpu or fpu(outgoing) != post_fpu:
        raise ValueError("unpaired x87 state across the building ray")
    scan_words = dwords(after)
    if block(scan_words[:8], scan["filter"], 8) != filter_words or len(scan_words) != 16:
        raise ValueError("7e90 received another filter")
    visitor = block(scan_words[8:], scan_words[8][0], 8)
    scale = visitor[:3]
    if visitor[3] != 0 or visitor[4:7] != origin or visitor[7] != provider["mode"]:
        raise ValueError("7e90 visitor args disagree")

    root = block(dwords(state_in)[:16], mesh["root"], 16)
    cache_before = block(dwords(state_in)[16:], base + 0x268, 32)[1:22]
    cache_after = block(dwords(state_out)[:32], base + 0x268, 32)[1:22]
    if cache_before != cache_after or cache_before[0] != pose["cached_mode"]:
        raise ValueError("unexpected building cache mutation")

    nodes = [index for index, line in enumerate(lines) if line.startswith("MESH_NODE ")]
    if not (len(nodes) == mesh["count"] == state["nodes_recorded"] == 32):
        raise ValueError("expected 32 paired node entries")
    if any(not positions[8] < index < positions[9] for index in nodes):
        raise ValueError("node outside live 7e90 scan")
    rows = []
    resource_group = {}
    for ordinal, (start, end) in enumerate(zip(nodes, nodes[1:] + [positions[9]])):
        node = named(lines[start])
        if node["ordinal"] != ordinal or node["node"] != mesh["nodes"] + ordinal * 0x130:
            raise ValueError(f"unexpected node order at {ordinal}")
        source = resource_group.setdefault(node["source"], len(resource_group))
        if node["slot"]:
            data = dwords(lines[start + 1 : end])
            sphere = block(data[:4], node["slot"] + 0x20, 4)
            matrix = block(data[4:], node["node"] + 0x20, 16)
        else:
            if dwords(lines[start + 1 : end]):
                raise ValueError(f"null node slot has geometry at {ordinal}")
            sphere, matrix = [], []
        rows.append(["node", str(ordinal), str(source), node["resource_ordinal"], node["stage"],
                     node["flags"], node["slot"], *sphere, *matrix])
    if len(resource_group) != 2 or [int(row[1]) for row in rows if not row[6]] != [0, 28]:
        raise ValueError("unexpected building model cohorts")
    return [
        ["ray", str(2), provider["scene"], provider["provider"], delegated["receiver"],
         provider["mode"], *origin, *filter_words, *hit_before, *hit_after, returned["eax"]],
        ["fpu", "pre", *pre_fpu],
        ["fpu", "post", *post_fpu],
        ["mesh", base, init["scale_gate"] & 0xff, init["dirty_count"], init["pose_state"],
         backend["slot18"] - ngi_base, backend["slot78"] - ngi_base, backend["mxcsr"], *scale, *root],
        ["cache", "pre", *cache_before], ["cache", "post", *cache_after], *rows,
    ]


def self_test(text):
    if extended_word("-0.000000000000000000000e+0000") != "00000000000000000080":
        raise AssertionError("negative zero encoding")
    if extended_word("1.000000000000000000000e+0000") != "0000000000000080ff3f":
        raise AssertionError("unit encoding")
    for mutation in (
        text.replace("PROVIDER_OUT seq=2 ", "PROVIDER_OUT seq=1 ", 1),
        text.replace("MESH_NODE ordinal=1 ", "MESH_NODE ordinal=0 ", 1),
        text.replace("quit:", "", 1),
        text.replace("-1.246380805969238281250e-0001", "-1.2e-0001"),
    ):
        try:
            parse(mutation)
        except ValueError:
            continue
        raise AssertionError("accepted a broken capture")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    text = args.log.read_text(encoding="ascii", errors="replace")
    rows = parse(text)
    if args.self_test:
        self_test(text)
    for row in rows:
        print("\t".join(f"{word:08x}" if isinstance(word, int) else word for word in row))


if __name__ == "__main__":
    main()
