"""Convert a Control+0x14610 direction capture into a Rust replay."""

import argparse
from collections import Counter
from pathlib import Path
import re
import struct

from animesh_pose_pivot_live import ASSIGN, Record

MARKER = re.compile(r'BODY_DIR_(IN|OUT|ENDPOINTS|COMPLETE) ')
DONE = re.compile(r'CAM_CAPTURE_DONE directions=(\d+)')
ORDER = ('IN', 'OUT', 'ENDPOINTS', 'COMPLETE')
KEYS = ('tid', 'owner', 'sp', 'e4')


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
                name, bits = match.groups()
                if name in active.fields or len(bits) > 8:
                    raise ValueError(f'line {line}: invalid or duplicate field {name}')
                active.fields[name] = int(bits, 16)
                rest = rest[match.end():]
            active.body(rest.strip())
    if active:
        yield active


def direction_request(entry, output, endpoints, complete):
    if any(point.fields[field] != entry.fields[field]
           for point in (output, endpoints, complete) for field in KEYS):
        raise ValueError(f'line {entry.line}: mismatched helper, endpoints or displacement')
    if output.fields['dc'] != entry.fields['dc'] or endpoints.fields['dc'] != complete.fields['dc']:
        raise ValueError(f'line {entry.line}: DCh changed between mismatched stages')
    if entry.fields['out'] != output.fields['out']:
        raise ValueError(f'line {entry.line}: unknown direction output')
    if entry.fpu is None or output.fpu is None or entry.mxcsr is None or output.mxcsr is None:
        raise ValueError(f'line {entry.line}: missing arithmetic state')
    cw, sw, tw = entry.fpu
    if cw != 0x7f or tw != 0xffff:
        raise ValueError(f'line {entry.line}: unsupported CW or occupied x87 registers')
    owner = entry.fields['owner']
    if entry.fields['state'] != owner + 0x100:
        raise ValueError(f'line {entry.line}: different phase state pointer')
    gates = [entry.fields[key] for key in ('bypass', 'mode', 'scene')]
    caps_ptr = entry.fields['caps']
    if caps_ptr:
        caps = entry.words(caps_ptr + 0x18, 3)
    elif gates[0] & 0xff or (gates[1] and gates[2]):
        # These words are not read when the symmetric cap is bypassed.
        caps = [0x7fc05afe] * 3
    else:
        raise ValueError(f'line {entry.line}: missing active velocity caps')
    velocity = entry.words(owner + 0x1c8, 3)
    limits = entry.words(owner + 0x124, 6)
    matrix = entry.words(owner + 0x2a4, 16)
    request = struct.pack('<33IHH', 1, *gates, *velocity, *caps, *limits, *matrix,
                          entry.mxcsr, sw, tw) + bytes(80)
    obtained = struct.pack('<7I4H', *output.words(output.fields['out'], 3),
                           *output.words(owner + 0x1c8, 3), output.mxcsr, *output.fpu, 0)
    return request, obtained, (bool(gates[0] & 0xff), bool(gates[1]), bool(gates[2]))


def convert(raw):
    totals = Counter()
    rows = []
    active = []
    for record in records(raw):
        if record.kind != ORDER[len(active)]:
            raise ValueError(f'line {record.line}: unexpected stage {record.kind}')
        active.append(record)
        if len(active) == len(ORDER):
            req, got, gates = direction_request(*active)
            totals[gates] += 1
            rows.append((f'{active[0].line}:{active[-1].line}', req.hex(), got.hex()))
            active.clear()
    if active or not rows or DONE.findall(raw) != [str(len(rows))]:
        raise ValueError('capture did not reach the direction completion marker')
    return rows, totals


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('capture', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    try:
        if (args.capture.resolve() == args.output.resolve()
                or args.output.exists() and args.capture.samefile(args.output)):
            parser.error('output must differ from capture')
        rows, totals = convert(args.capture.read_text(encoding='utf-8-sig', errors='replace'))
        with args.output.open('w', encoding='ascii', newline='\n') as output:
            output.write('# label, 216-byte request, 36 observed direction/velocity/FP bytes in hex\n')
            output.write('# fixture sets unrecorded empty x87 register bytes to zero\n')
            for row in rows:
                output.write('\t'.join(row) + '\n')
        print(dict(totals))
    except (KeyError, ValueError, OSError, struct.error) as error:
        parser.exit(1, f'{parser.prog}: {error}\n')


if __name__ == '__main__':
    main()
