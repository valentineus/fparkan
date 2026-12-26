"""Project a Control+0x15a50 CDB capture into a portable Rust replay."""

import argparse
from collections import Counter
from itertools import combinations
from os import getenv
from pathlib import Path
import re
import struct
import subprocess

from control_pose_correction_live import FIELDS, MEMORY, Record


MARKER = re.compile(
    r'OFFSET_IMAGE base=(?P<base>[0-9a-f]{8})|'
    r'(?P<kind>POSE_ENTRY|POSE_PIVOT|POSE_OUTPUT|TERRAIN_POSE) (?=tid=[0-9a-f]+\b)'
)
ENTRY_FIELDS = {'tid', 'owner', 'scene', 'mesh', 'state', 'flags', 'e4', 'alpha', 'weight'}
PIVOT_FIELDS = {'tid', 'owner', 'e4'}
OUTPUT_FIELDS = {'tid', 'owner', 'scene', 'mesh', 'e4'}
CELL = 0x3F800000
MXCSR = 0x1FBB
UNOBSERVED_OUTPUT = 0x7FC0DEF1
RESPONSE_SIZE = 164


def read_body(record, text):
    if match := MEMORY.fullmatch(text):
        address = int(match[1], 16)
        for index, _ in enumerate(match[2].split()):
            if address + 4 * index in record.memory:
                raise ValueError(f'line {record.line}: repeated memory address')
    record.parse(text)


def read_records(path):
    current = None
    image = 0
    for line, text in enumerate(path.read_text(encoding='utf-8-sig').splitlines(), 1):
        markers = list(MARKER.finditer(text))
        if not markers:
            if current is not None:
                read_body(current, text)
            continue
        for index, marker in enumerate(markers):
            if current is not None:
                yield current
                current = None
            if match := marker['base']:
                image = int(match, 16)
                yield Record('image', line, image, {})
                continue
            kind = marker['kind']
            if kind == 'TERRAIN_POSE':
                continue
            end = markers[index + 1].start() if index + 1 < len(markers) else len(text)
            rest = text[marker.end():end].strip() + ' '
            match = FIELDS.match(rest)
            if not match or not image:
                raise ValueError(f'line {line}: missing call fields or Control image base')
            fields = {}
            for token in match[0].split():
                name, value = token.split('=')
                if name in fields or len(value) > 8:
                    raise ValueError(f'line {line}: invalid or duplicate field {name}')
                fields[name] = int(value, 16)
            expected = {'POSE_ENTRY': ENTRY_FIELDS, 'POSE_PIVOT': PIVOT_FIELDS,
                        'POSE_OUTPUT': OUTPUT_FIELDS}[kind]
            if fields.keys() != expected:
                raise ValueError(f'line {line}: {kind} fields {sorted(fields)} != {sorted(expected)}')
            current = Record(kind, line, image, fields)
            read_body(current, rest[match.end():].rstrip())
    if current is not None:
        yield current


def exact_words(record, *ranges):
    required = [address + 4 * index for address, count in ranges for index in range(count)]
    if list(record.memory) != required:
        raise ValueError(f'line {record.line}: unexpected address range')
    return [word for address, count in ranges for word in record.words(address, count)]


def fpu(record):
    if record.fpu is None or record.fpu[0] != 0x007F:
        raise ValueError(f'line {record.line}: expected x87 CW 0x007f')
    return record.fpu


def pack_input(entry, pivot):
    fields = entry.fields
    owner = fields['owner']
    if fields['state'] != owner + 0x100:
        raise ValueError(f'line {entry.line}: state differs from owner+0x100')
    clock_and_pose = exact_words(entry, (owner + 0xD8, 9), (owner + 0x20C, 4),
                                 (owner + 0x234, 8), (owner + 0x264, 32),
                                 (owner + 0x168, 3), (owner + 0x184, 3))
    if fields['e4'] != clock_and_pose[3]:
        raise ValueError(f'line {entry.line}: E4 field differs from owner clock memory')
    pose = clock_and_pose[9:-6]
    pivots = clock_and_pose[-6:]
    scene_pivot = (0, 0, 0)
    if pivot is not None:
        if not pivot.memory or pivot.fpu is not None:
            raise ValueError(f'line {pivot.line}: expected only the pivot vector')
        address = min(pivot.memory)
        if address == 0 or address % 4:
            raise ValueError(f'line {pivot.line}: invalid pivot vector address')
        scene_pivot = exact_words(pivot, (address, 3))
    _, status, tags = fpu(entry)
    if tags != 0xFFFF:
        raise ValueError(f'line {entry.line}: occupied ST register bits were not captured')
    return (
        struct.pack('<5IHH', fields['flags'], fields['alpha'], fields['weight'],
                    CELL, MXCSR, status, tags)
        + bytes(80)
        + struct.pack('<69I', *pose, *([UNOBSERVED_OUTPUT] * 16), *pivots, *scene_pivot)
    )


def convert(path, allow_partial_tail):
    pending = {}
    counts = Counter()
    rows = []
    for record in read_records(path):
        if record.kind == 'image':
            if pending:
                raise ValueError(f'line {record.line}: Control reloaded during an unfinished call')
            continue
        fields = record.fields
        thread = fields['tid']
        if record.kind == 'POSE_ENTRY':
            if thread in pending:
                raise ValueError(f'line {record.line}: entry before previous return')
            pending[thread] = (record, None)
            continue
        if thread not in pending:
            raise ValueError(f'line {record.line}: {record.kind} without entry')
        entry, pivot = pending[thread]
        if any(fields[key] != entry.fields[key] for key in ('owner', 'e4')):
            raise ValueError(f'line {record.line}: owner or E4 changed within call')
        if record.kind == 'POSE_PIVOT':
            if pivot is not None or entry.fields['flags'] & 0x10000:
                raise ValueError(f'line {record.line}: unexpected pivot callback')
            pending[thread] = (entry, record)
            continue
        if any(fields[key] != entry.fields[key] for key in ('scene', 'mesh')):
            raise ValueError(f'line {record.line}: scene or mesh changed within call')
        direct = bool(entry.fields['flags'] & 0x10000)
        if direct != (pivot is None):
            raise ValueError(f'line {record.line}: missing pivot callback')
        matrix = exact_words(record, (fields['owner'] + 0x2E4, 16))
        observed = struct.pack('<16I3H', *matrix, *fpu(record))
        branch = 'direct' if direct else 'pivot'
        counts[branch] += 1
        rows.append((f'{branch}:{entry.line}:{record.line}',
                     pack_input(entry, pivot).hex(), observed.hex()))
        del pending[thread]
    if pending:
        if not allow_partial_tail or len(pending) != 1:
            raise ValueError('capture ended before a Control+0x15a50 return')
        entry, pivot = next(iter(pending.values()))
        if not rows or entry.line <= int(rows[-1][0].rsplit(':', 1)[1]):
            raise ValueError(f'line {entry.line}: incomplete record is not the final call')
        pack_input(entry, pivot)
        counts['dropped unfinished tail'] += 1
    if not rows:
        raise ValueError('capture contains no complete Control+0x15a50 calls')
    return rows, counts


def capture_native(rows, oracle_exe, control_dll):
    request = b''.join(bytes.fromhex(packet) for _, packet, _ in rows)
    process = subprocess.run([oracle_exe, control_dll], input=request, capture_output=True)
    if process.returncode != 0:
        error = process.stderr.decode(errors='replace').strip()
        raise ValueError(f'oracle exited with code {process.returncode}' +
                         (f' ({error})' if error else ''))
    data = process.stdout
    if len(data) != len(rows) * RESPONSE_SIZE:
        raise ValueError(f'oracle returned {len(data)} bytes for {len(rows)} requests')
    native_rows = []
    for index, (label, packet, observed) in enumerate(rows):
        start = index * RESPONSE_SIZE
        response = data[start:start + RESPONSE_SIZE]
        projected = response[:64] + response[72:78]
        if projected != bytes.fromhex(observed):
            raise ValueError(f'{label}: oracle differs from the observed matrix or x87 state')
        native_rows.append((label, packet, response.hex()))
    return native_rows


def same_path(first, second):
    return first.resolve() == second.resolve() or (
        first.exists() and second.exists() and first.samefile(second)
    )


def write_replay(path, header, rows):
    with path.open('w', encoding='ascii', newline='\n') as out:
        out.write(header + '\n')
        out.write(f'# fixture inputs: MXCSR={MXCSR:08x}, Ngi cell={CELL:08x}, empty ST bytes=zero, '
                  f'prior T2e4={UNOBSERVED_OUTPUT:08x} repeated\n')
        for row in rows:
            out.write('\t'.join(row) + '\n')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('input', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--allow-partial-tail', action='store_true',
                        help='allow one final call without a return in a time-limited capture')
    parser.add_argument('--native-output', type=Path, help='also write full native oracle replies')
    parser.add_argument('--oracle-exe', type=Path, help='path to the stand-alone x86 oracle')
    parser.add_argument('--gog-root', type=Path, help='folder containing the GOG Control.dll')
    args = parser.parse_args()
    if args.native_output is None and (args.oracle_exe is not None or args.gog_root is not None):
        parser.error('--oracle-exe and --gog-root require --native-output')
    paths = [args.input, args.output]
    if args.native_output is not None:
        default_exe = Path(__file__).resolve().parents[2] / 'target/oracle/control-pose-interpolation.exe'
        oracle_exe = args.oracle_exe or Path(getenv('FPARKAN_CONTROL_POSE_INTERPOLATION_ORACLE',
                                                    str(default_exe)))
        gog_root = args.gog_root or Path(getenv('FPARKAN_GOG_ROOT', r'C:\GOG Games\Parkan - Iron Strategy'))
        control_dll = gog_root / 'Control.dll'
        paths.extend((args.native_output, oracle_exe, control_dll))
    try:
        if any(same_path(first, second) for first, second in combinations(paths, 2)):
            parser.error('input and output paths must be distinct')
        rows, counts = convert(args.input, args.allow_partial_tail)
        if args.native_output is not None:
            native_rows = capture_native(rows, oracle_exe.resolve(), control_dll.resolve())
        write_replay(args.output, '# label, 380-byte request, 70 observed bytes: T2e4, CW/SW/TW', rows)
        if args.native_output is not None:
            write_replay(args.native_output, '# label, 380-byte request, 164-byte native oracle reply',
                         native_rows)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f'{parser.prog}: {error}\n')
    print(', '.join(f'{name}={count}' for name, count in sorted(counts.items())))


if __name__ == '__main__':
    main()
