"""Convert a local AniMesh root-pivot and Control pose trace into a Rust replay."""

import argparse
from collections import Counter
from dataclasses import dataclass, field
from hashlib import sha256
from pathlib import Path
import re
import struct


MARKER = re.compile(r'PIVOT_(POSE_IN|ENTRY|MODEL|RETURN|POSE_OUT) ')
ASSIGN = re.compile(r'(\w+)=([a-f0-9]+)\s+')
VECTOR = re.compile(r'([a-f0-9]{8})\s+([a-f0-9]{4}(?:[a-f0-9]{4})?'
                    r'(?:\s+[a-f0-9]{4}(?:[a-f0-9]{4})?)*)\s*')
FPU = re.compile(r'fpcw=([a-f0-9]{4}):.*fpsw=([a-f0-9]{4}):.*fptw=([a-f0-9]{4})', re.I)
MXCSR = re.compile(r'mxcsr=([a-f0-9]{8})', re.I)
DONE = re.compile(r'CAM_CAPTURE_DONE pivots=(\d+)')
ORDER = ('POSE_IN', 'ENTRY', 'MODEL', 'RETURN', 'POSE_OUT')


@dataclass
class Record:
    kind: str
    line: int
    fields: dict[str, int] = field(default_factory=dict)
    memory: dict[tuple[int, int], int] = field(default_factory=dict)
    fpu: tuple[int, int, int] | None = None
    mxcsr: int | None = None

    def body(self, row):
        if match := VECTOR.fullmatch(row):
            address = int(match[1], 16)
            for word in match[2].split():
                size = len(word) // 2
                key = (address, size)
                if key in self.memory:
                    raise ValueError(f'line {self.line}: duplicate word at {address:08x}')
                self.memory[key] = int(word, 16)
                address += size
        if match := FPU.search(row):
            if self.fpu is not None:
                raise ValueError(f'line {self.line}: duplicate x87 state')
            self.fpu = tuple(int(bits, 16) for bits in match.groups())
        if match := MXCSR.fullmatch(row):
            if self.mxcsr is not None:
                raise ValueError(f'line {self.line}: duplicate MXCSR')
            self.mxcsr = int(match[1], 16)

    def words(self, address, count, size=4):
        try:
            return [self.memory[(address + index * size, size)] for index in range(count)]
        except KeyError as missing:
            raise ValueError(f'line {self.line}: missing word at {missing.args[0][0]:08x}') from missing


def records(text):
    previous = None
    for line, raw in enumerate(text.splitlines(), 1):
        markers = list(MARKER.finditer(raw))
        if not markers:
            if previous is not None:
                previous.body(raw)
            continue
        for index, marker in enumerate(markers):
            if previous is not None:
                yield previous
            previous = Record(marker[1], line)
            end = markers[index + 1].start() if index + 1 < len(markers) else len(raw)
            tail = raw[marker.end():end] + ' '
            while assignment := ASSIGN.match(tail):
                key, bits = assignment.groups()
                if key in previous.fields or len(bits) > 8:
                    raise ValueError(f'line {line}: invalid or repeated field {key}')
                previous.fields[key] = int(bits, 16)
                tail = tail[assignment.end():]
            previous.body(tail.strip())
    if previous:
        yield previous


def equal(left, right, fields):
    for key in fields:
        if left.fields[key] != right.fields[key]:
            raise ValueError(f'lines {left.line}, {right.line}: different {key}')


def arithmetic_state(record, registers=None):
    registers = registers or record
    if registers.fpu is None or registers.fpu[0] != 0x007f or registers.mxcsr is None:
        raise ValueError(f'line {registers.line}: missing or unsupported x87/SSE state')
    if registers.fpu[2] != 0xffff:
        raise ValueError(f'line {registers.line}: occupied x87 register bytes were not captured')
    return [record.fields['cell'], registers.mxcsr, *registers.fpu]


def pack_call(pre, entry, model, returned, post):
    equal(pre, entry, ('tid', 'owner', 'mesh', 'e4', 'd4'))
    equal(pre, post, ('tid', 'owner', 'mesh', 'scene', 'e4', 'd4'))
    equal(entry, returned, ('tid', 'owner', 'mesh', 'e4', 'out'))
    if entry.fields['selector'] or pre.fields['flags'] & 0x10000:
        raise ValueError(f'line {entry.line}: unexpected pivot call')
    if entry.words(entry.fields['out'], 3) != [0, 0, 0]:
        raise ValueError(f'line {entry.line}: initial pivot differs from zero')
    author = model.words(model.fields['author'], 4, 2)
    map_base, key_base, frames = (model.fields[key] for key in ('map', 'keys', 'frames'))
    map_index, last_key = author[2:]
    if last_key >= 0x400 or (map_index != 0xffff and frames > 0x800):
        raise ValueError(f'line {model.line}: source table exceeds the capture limits')
    if map_index == 0xffff:
        frame_map = []
    else:
        frame_map = model.words(map_base + 2 * map_index, frames, 2)
    key_words = model.words(key_base, (last_key + 1) * 6)
    mesh = entry.fields['mesh']
    owner = pre.fields['owner']
    pivot_response = returned.words(returned.fields['out'], 3)
    matrix_response = post.words(owner + 0x2e4, 16)
    # The packed model contains only the observed author row and its frame-map slice.
    scale_words = entry.words(mesh + 0x154, 4)
    pivot_header = [entry.fields['selector'], entry.fields['decode_scale'], map_index,
                    last_key, frames, len(frame_map)]
    pivot_header += scale_words + entry.words(mesh + 0x1e4, 6) + arithmetic_state(entry, model)
    pivot_input = (struct.pack('<21I', *pivot_header)
                   + struct.pack(f'<{len(frame_map)}H', *frame_map)
                   + struct.pack(f'<{len(key_words)}I', *key_words))
    pivot_observed = struct.pack('<8I', *pivot_response, *arithmetic_state(returned))
    control_header = [pre.fields[key] for key in ('flags', 'alpha', 'weight')] + arithmetic_state(pre)
    control_header += pre.words(owner + 0x20c, 4) + pre.words(owner + 0x234, 8)
    control_header += pre.words(owner + 0x264, 48) + pre.words(owner + 0x168, 3)
    control_header += pre.words(owner + 0x184, 3)
    control_input = struct.pack('<74I', *control_header)
    control_observed = struct.pack('<21I', *matrix_response, *arithmetic_state(post))
    return (pivot_input, pivot_observed, control_input, control_observed), bool(scale_words[0] & 0xff)


def convert(text):
    current = []
    rows = []
    totals = Counter()
    for record in records(text):
        if record.kind != ORDER[len(current)]:
            raise ValueError(f'line {record.line}: expected {ORDER[len(current)]}, got {record.kind}')
        current.append(record)
        if len(current) == len(ORDER):
            packed, scaled = pack_call(*current)
            rows.append((f'{current[0].line}:{current[-1].line}', *[part.hex() for part in packed]))
            totals['scaled' if scaled else 'unscaled'] += 1
            current.clear()
    if current or not rows or DONE.findall(text) != [str(len(rows))]:
        raise ValueError('capture is incomplete or its completion total disagrees')
    return rows, totals


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('input', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    try:
        if (args.input.resolve() == args.output.resolve()
                or args.output.exists() and args.input.samefile(args.output)):
            parser.error('output must differ from input')
        raw = args.input.read_bytes()
        rows, totals = convert(raw.decode('utf-8-sig'))
        with args.output.open('w', encoding='ascii', newline='\n') as output:
            output.write('# label, AniMesh request/observed, Control request/observed in hex\n')
            output.write('# model contains one author row and its map slice. Empty ST residue is absent\n')
            for row in rows:
                output.write('\t'.join(row) + '\n')
        print(sha256(raw).hexdigest(), len(rows), dict(totals))
    except (OSError, ValueError, KeyError, struct.error) as error:
        parser.exit(1, f'{parser.prog}: {error}\n')


if __name__ == '__main__':
    main()
