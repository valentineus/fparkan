"""Convert a Control body displacement capture into a portable Rust replay."""

import argparse
from collections import Counter
from pathlib import Path
import re
import struct

from animesh_pose_pivot_live import ASSIGN, Record

MARKER = re.compile(r'BODY_STEP_(IN|OUT) ')
DONE = re.compile(r'CAM_CAPTURE_DONE displacements=(\d+)')
KEY = ('tid', 'owner', 'sp', 'mode', 'e4', 'dc')


def records(text):
    active = None
    for line, raw in enumerate(text.splitlines(), 1):
        markers = list(MARKER.finditer(raw))
        if not markers:
            if active:
                active.body(raw)
            continue
        for index, marker in enumerate(markers):
            if active:
                yield active
            active = Record(marker[1], line)
            end = markers[index + 1].start() if index + 1 < len(markers) else len(raw)
            rest = raw[marker.end():end] + ' '
            while match := ASSIGN.match(rest):
                name, value = match.groups()
                if name in active.fields or len(value) > 8:
                    raise ValueError(f'line {line}: duplicate or invalid field {name}')
                active.fields[name] = int(value, 16)
                rest = rest[match.end():]
            active.body(rest.strip())
    if active:
        yield active


def packet(entry, exit):
    owner = entry.fields['owner']
    if any(entry.fields[key] != exit.fields[key] for key in KEY):
        raise ValueError(f'lines {entry.line}/{exit.line}: mismatched entry and return')
    if entry.fpu is None or exit.fpu is None or entry.mxcsr is None or exit.mxcsr is None:
        raise ValueError(f'line {entry.line}: absent floating-point state')
    cw, sw, tw = entry.fpu
    if cw != 0x007f or tw != 0xffff:
        raise ValueError(f'line {entry.line}: unsupported CW or occupied x87 registers')
    mode = {0x15920: 0, 0x15990: 1}.get(entry.fields['mode'])
    if mode is None or bool(entry.fields['flags'] & 0x10000) != (mode == 0):
        raise ValueError(f'line {entry.line}: unexpected movement branch')
    vector = entry.words(entry.fields['vec'], 3)
    current = entry.words(owner + 0x264, 16)
    previous_velocity = entry.words(owner + 0x200, 3)
    request = struct.pack('<25IHH', mode, entry.fields['seconds'], entry.mxcsr, *vector,
                          *current, *previous_velocity, sw, tw) + bytes(80)
    observed = struct.pack('<20I4H', *exit.words(owner + 0x264, 16),
                           *exit.words(owner + 0x200, 3), exit.mxcsr, *exit.fpu, 0)
    return mode, request, observed


def convert(data):
    rows = []
    counts = Counter()
    entry = None
    for record in records(data):
        if record.kind == 'IN' and entry is None:
            entry = record
        elif record.kind == 'OUT' and entry is not None:
            mode, request, observed = packet(entry, record)
            counts[mode] += 1
            rows.append((f'{entry.line}:{record.line}', request.hex(), observed.hex()))
            entry = None
        else:
            raise ValueError(f'line {record.line}: unexpected {record.kind}')
    if entry or not rows or DONE.findall(data) != [str(len(rows))]:
        raise ValueError('movement capture did not complete')
    return rows, counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('capture', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    try:
        if (args.capture.resolve() == args.output.resolve()
                or args.output.exists() and args.capture.samefile(args.output)):
            parser.error('output must differ from capture')
        rows, counts = convert(args.capture.read_text(encoding='utf-8-sig', errors='replace'))
        with args.output.open('w', encoding='ascii', newline='\n') as output:
            output.write('# label, 184-byte request, 88 observed bytes in hex\n')
            output.write('# fixture input sets bytes of the empty x87 registers to zero\n')
            for row in rows:
                output.write('\t'.join(row) + '\n')
        print(f'0x15920={counts[0]}, 0x15990={counts[1]}')
    except (KeyError, ValueError, OSError, struct.error) as error:
        parser.exit(1, f'{parser.prog}: {error}\n')


if __name__ == '__main__':
    main()
