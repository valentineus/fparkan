"""Convert local CDB camera-motion captures into Rust replay tables."""

import argparse
from collections import Counter, defaultdict
import csv
from dataclasses import dataclass, field
from pathlib import Path
import re


MARKER = re.compile(
    r"(MOTION_SET|CAM_PRE_CPT|OFFSET_SET decay|OFFSET_SET transition|"
    r"OFFSET_ENTRY|OFFSET_ACTIVE) (?=device=[0-9a-f]{8}\b)"
)
FIELDS = re.compile(r"(?:\w+=[0-9a-f]{8} )+")
DONE = re.compile(r"^CAM_CAPTURE_DONE(?: active=(\d+) nonzero=(\d+))?(?: quit:)?$")
MEMORY = re.compile(r"([0-9a-f]{8})  +([0-9a-f]{8}(?: +[0-9a-f]{8}){0,3})\s*")
FPU = re.compile(
    r"fpcw=([0-9a-fA-F]{4}):.*fpsw=([0-9a-fA-F]{4}):.*fptw=([0-9a-fA-F]{4})"
)


@dataclass
class Record:
    kind: str
    line: int
    fields: dict[str, int]
    memory: dict[int, int] = field(default_factory=dict)
    first_address: int | None = None
    fpu: tuple[int, int, int] | None = None

    def words(self, address, count):
        try:
            return [self.memory[address + 4 * index] for index in range(count)]
        except KeyError as missing:
            raise ValueError(f"line {self.line}: missing word {missing.args[0]:08x}") from missing

    def add_memory(self, text):
        if match := MEMORY.fullmatch(text):
            address = int(match[1], 16)
            if self.first_address is None:
                self.first_address = address
            for index, value in enumerate(match[2].split()):
                word = address + 4 * index
                if word in self.memory:
                    raise ValueError(f"line {self.line}: duplicate word {word:08x}")
                self.memory[word] = int(value, 16)


def read_records(path):
    current = None
    active = nonzero = 0
    for line, text in enumerate(path.read_text(encoding="utf-8-sig").splitlines(), 1):
        if done := DONE.fullmatch(text.rstrip()):
            if current is not None:
                raise ValueError(f"line {current.line}: incomplete capture")
            if done[1] and (active, nonzero) != (int(done[1]), int(done[2])):
                raise ValueError(f"line {line}: offset totals disagree with the capture")
            return
        markers = list(MARKER.finditer(text))
        if markers:
            # CDB may put a setter and the next entry on the same line.
            for index, marker in enumerate(markers):
                end = markers[index + 1].start() if index + 1 < len(markers) else len(text)
                rest = text[marker.end():end].strip() + " "
                values = FIELDS.match(rest)
                if values is None:
                    raise ValueError(f"line {line}: missing camera fields")
                fields = {}
                for item in values[0].split():
                    name, bits = item.split("=")
                    if name in fields:
                        raise ValueError(f"line {line}: duplicate field {name}")
                    fields[name] = int(bits, 16)
                record = Record(marker[1], line, fields)
                if record.kind.startswith("OFFSET_SET"):
                    yield record
                else:
                    if current is not None:
                        raise ValueError(f"line {current.line}: missing floating-point state")
                    current = record
                    current.add_memory(rest[values.end():].removeprefix("fpu "))
            continue
        if current is None:
            continue
        if match := FPU.fullmatch(text):
            current.fpu = tuple(int(bits, 16) for bits in match.groups())
            if current.kind == "OFFSET_ACTIVE":
                active += 1
                vector = current.words(current.fields["device"] + 0xbc, 3)
                nonzero += any(word & 0x7fffffff for word in vector)
            yield current
            current = None
        else:
            current.add_memory(text)
    raise ValueError("capture did not reach CAM_CAPTURE_DONE")


def paired_rows(records):
    latest = {}
    for record in records:
        device = record.fields["device"]
        if record.kind == "MOTION_SET":
            latest[device] = record
            continue
        if record.kind != "CAM_PRE_CPT":
            continue
        setter = latest.get(device)
        if setter is None or setter.fields["e4"] != record.fields["e4"]:
            continue
        if any(setter.fields[name] != record.fields[name] for name in ("owner", "f0")):
            raise ValueError(f"line {record.line}: clock pair disagrees on owner or F0")
        del latest[device]
        cw, set_sw, set_tw = setter.fpu
        pre_cw, pre_sw, pre_tw = record.fpu
        if cw != pre_cw:
            raise ValueError(f"line {record.line}: CW changed between setter and prefix")
        yield dict(
            set_line=setter.line, pre_line=record.line, device=device,
            owner=record.fields["owner"], mesh=record.fields["mesh"], e4=record.fields["e4"],
            cw=cw, set_sw=set_sw, set_tw=set_tw, pre_sw=pre_sw, pre_tw=pre_tw,
            signal=setter.words(setter.first_address, 3), before=setter.words(device + 0xa0, 14),
            after=record.words(device + 0xa0, 14),
        )


def physical_rows(records):
    devices = defaultdict(set)
    for record in records:
        if record.kind == "MOTION_SET":
            devices[record.fields["owner"]].add(record.fields["device"])
    rows = []
    previous = {}
    for record in records:
        if record.kind != "MOTION_SET":
            continue
        device, owner, e4, f0 = (record.fields[name] for name in ("device", "owner", "e4", "f0"))
        cached = record.words(owner + 0x664, 3)
        if owner in previous and len(devices[owner]) == 1:
            previous[owner]["next_cached"] = cached
        row = dict(
            line=record.line, device=device, owner=owner, e4=e4, f0=f0, cached=cached,
            current=record.words(owner + 0x264, 16), prior=record.words(owner + 0x2a4, 16),
            signal=record.words(record.first_address, 3), next_cached=[],
        )
        rows.append(row)
        previous[owner] = row
    return rows


def offset_rows(records):
    latest_setter = {}
    entry = None
    for record in records:
        device = record.fields["device"]
        if record.kind.startswith("OFFSET_SET"):
            latest_setter[device] = record
        elif record.kind == "OFFSET_ENTRY":
            # Only one active invocation on the traced thread. An intervening
            # entry with no prefix means the receiver gate returned early.
            entry = record
        elif record.kind == "OFFSET_ACTIVE":
            keys = ("device", "owner", "mesh", "e4", "a0", "f4", "f8")
            if entry is None or any(entry.fields[key] != record.fields[key] for key in keys):
                raise ValueError(f"line {record.line}: prefix has no matching entry")
            cw, entry_sw, entry_tw = entry.fpu
            active_cw, active_sw, active_tw = record.fpu
            if active_cw != cw:
                raise ValueError(f"line {record.line}: CW changed across the offset")
            owner, e4 = record.fields["owner"], record.fields["e4"]
            setter = latest_setter.get(device)
            if setter is not None and setter.fields["owner"] != owner:
                setter = None
            yield dict(
                entry_line=entry.line, active_line=record.line, device=device, owner=owner, e4=e4,
                cw=cw, entry_sw=entry_sw, entry_tw=entry_tw, active_sw=active_sw, active_tw=active_tw,
                input=entry.words(device + 0xa0, 14), offset=record.words(device + 0xbc, 3),
                a0=record.fields["a0"], owner_clock=entry.words(owner + 0xd8, 9),
                sample=record.words(record.fields["mesh"] + 0x1e4, 7)
                if record.fields["mesh"] else [],
                set_line=setter.line if setter else 0,
                set_owner=setter.fields["owner"] if setter else 0,
                set_e4=setter.fields["e4"] if setter else 0,
                set_a0=setter.fields["a0"] if setter else 0,
            )
            entry = None


def write_tsv(path, rows):
    if not rows:
        raise ValueError(f"no observations for {path}")

    def format_field(key, value):
        if isinstance(value, list):
            return ",".join(f"{word:08x}" for word in value)
        return str(value) if key.endswith("line") else f"{value:08x}"

    with path.open("w", encoding="ascii", newline="") as output:
        writer = csv.DictWriter(output, delimiter="\t", fieldnames=rows[0].keys(), lineterminator="\n")
        writer.writeheader()
        writer.writerows({key: format_field(key, value) for key, value in row.items()} for row in rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind", choices=("paired", "offset", "physics"))
    parser.add_argument("log", type=Path)
    parser.add_argument("table", type=Path)
    args = parser.parse_args()
    records = list(read_records(args.log))
    convert = {"paired": paired_rows, "offset": offset_rows, "physics": physical_rows}
    rows = list(convert[args.kind](records))
    write_tsv(args.table, rows)
    print(dict(Counter(record.kind for record in records)))
    print(f"Wrote {len(rows)} {args.kind} observations to {args.table}")


if __name__ == "__main__":
    main()
