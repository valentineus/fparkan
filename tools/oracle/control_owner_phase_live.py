"""Convert a combined Control+0x59a0 and AniMesh+0x5df0 trace for replay."""

import argparse
from collections import Counter
from pathlib import Path
import re
import struct

from animesh_pose_pivot_live import ASSIGN, Record

MARKER = re.compile(r'P59P_(PIVOT_OUT|PIVOT|MODEL|DEVICE|GATE|IN|OUT) ')
DONE = re.compile(r'CAM_CAPTURE_DONE phase_devices=(\d+) phases=(\d+) outstanding=(\d+)')
ORIGIN = re.compile(r'OFFSET_IMAGE base=([0-9a-f]{8})')


def records(text):
    current = None
    for line, raw in enumerate(text.splitlines(), 1):
        markers = sorted([*MARKER.finditer(raw), *DONE.finditer(raw), *ORIGIN.finditer(raw)],
                         key=lambda marker: marker.start())
        if not markers:
            if current:
                current.body(raw)
            continue
        for index, marker in enumerate(markers):
            if current:
                yield current
            current = None
            if marker.re is ORIGIN:
                yield Record('IMAGE', line)
                continue
            if marker.re is DONE:
                yield Record('DONE', line, dict(pivots=int(marker[1]), phases=int(marker[2]),
                                               pending=int(marker[3])))
                continue
            current = Record(marker[1], line)
            end = markers[index + 1].start() if index + 1 < len(markers) else len(raw)
            tail = raw[marker.end():end] + ' '
            while match := ASSIGN.match(tail):
                key, word = match.groups()
                if key in current.fields:
                    raise ValueError(f'line {line}: repeated {key}')
                current.fields[key] = int(word, 16)
                tail = tail[match.end():]
            current.body(tail.strip())


def fp(cell_record, fp_record=None):
    fp_record = fp_record or cell_record
    if fp_record.fpu is None or fp_record.mxcsr is None:
        raise ValueError(f'line {fp_record.line}: missing arithmetic state')
    cw, sw, tw = fp_record.fpu
    if cw != 0x7f or tw != 0xffff:
        raise ValueError(f'line {fp_record.line}: unsupported CW or occupied x87 registers')
    return [cell_record.fields['cell'], fp_record.mxcsr, cw, sw, tw]


def full_calls(text):
    active = []
    completed = []
    done = None
    previous = None
    for record in records(text):
        kind = record.kind
        if done:
            raise ValueError(f'line {record.line}: extra record after stop marker')
        if kind == 'DONE':
            done = record
            continue
        if kind == 'IMAGE':
            if active:
                raise ValueError(f'line {record.line}: reload in an active call')
            continue
        if kind == 'IN':
            if record.fields['depth'] != len(active) + 1:
                raise ValueError(f'line {record.line}: incorrect invocation depth')
            active.append({'IN': record})
        elif kind == 'DEVICE':
            if previous is None or previous.kind != 'OUT':
                raise ValueError(f'line {record.line}: misplaced device result')
            completed[-1]['DEVICE'] = record
        else:
            if not active:
                raise ValueError(f'line {record.line}: visit without 59a0 entry')
            call = active[-1]
            start = call['IN']
            order = tuple(call)
            if kind in call:
                raise ValueError(f'line {record.line}: duplicate {kind}')
            if kind in ('PIVOT', 'PIVOT_OUT', 'OUT'):
                for key in ('sp', 'depth'):
                    if record.fields[key] != start.fields[key]:
                        raise ValueError(f'line {record.line}: unmatched {key}')
            expected = {
                ('IN',): ('GATE',),
                ('IN', 'GATE'): ('PIVOT', 'OUT'),
                ('IN', 'GATE', 'PIVOT'): ('MODEL',),
                ('IN', 'GATE', 'PIVOT', 'MODEL'): ('PIVOT_OUT',),
                ('IN', 'GATE', 'PIVOT', 'MODEL', 'PIVOT_OUT'): ('OUT',),
            }
            if kind not in expected.get(order, ()):
                raise ValueError(f'line {record.line}: unexpected {kind} after {order}')
            call[kind] = record
            if kind == 'OUT':
                for key in ('tid', 'owner', 'caller', 'scene'):
                    if start.fields[key] != record.fields[key]:
                        raise ValueError(f'line {record.line}: different {key} at exit')
                completed.append(active.pop())
        previous = record
    pivot_calls = [call for call in completed if 'PIVOT_OUT' in call]
    if active or not done or done.fields != {'pivots': len(pivot_calls),
                                             'phases': len(completed), 'pending': 0}:
        raise ValueError('no consistent completion marker or outstanding calls remain')
    return pivot_calls


def outline(call):
    entry, gate, pivot, model, pivot_out, leave = (call[key] for key in
                                                  ('IN', 'GATE', 'PIVOT', 'MODEL', 'PIVOT_OUT', 'OUT'))
    device = call.get('DEVICE')
    owner, mesh, scene = (entry.fields[key] for key in ('owner', 'mesh', 'scene'))
    tail = gate.fields['link'] != 0 and gate.fields['device'] != 0
    if tail != (device is not None) or gate.fields['device'] != leave.fields['device']:
        raise ValueError(f'line {entry.line}: movement device differs within call')
    if pivot.fields['out'] != pivot_out.fields['out'] or pivot.fields['selector']:
        raise ValueError(f'line {entry.line}: pivot pointer or selector changed')
    if pivot.words(pivot.fields['out'], 3) != [0, 0, 0]:
        raise ValueError(f'line {pivot.line}: pivot initialized unexpectedly')
    if entry.fields['flags'] & 0x10000:
        raise ValueError(f'line {pivot.line}: unexpected pivot for direct mode')
    matrix = leave.words(owner + 0x2e4, 16)
    if matrix != leave.words(scene + 0x778, 16):
        raise ValueError(f'line {leave.line}: scene selector 2 differs from owner')

    source = model.fields
    _, _, map_start, last = model.words(source['author'], 4, 2)
    if last >= 0x400 or (map_start != 0xffff and source['frames'] > 0x800):
        raise ValueError(f'line {model.line}: source table exceeds the capture limits')
    frame_map = []
    if map_start != 0xffff:
        frame_map = model.words(source['map'] + map_start * 2, source['frames'], 2)
    keys = model.words(source['keys'], 6 * (last + 1))
    scale = pivot.words(mesh + 0x154, 4)
    mesh_after = pivot.words(mesh + 0x1e4, 7)
    pivot_header = [pivot.fields['selector'], pivot.fields['decode'], map_start, last,
                    source['frames'], len(frame_map), *scale, *mesh_after[:6], *fp(pivot, model)]
    pivot_input = (struct.pack('<21I', *pivot_header) +
                   struct.pack(f'<{len(frame_map)}H', *frame_map) +
                   struct.pack(f'<{len(keys)}I', *keys))
    pivot_observed = struct.pack('<8I', *pivot_out.words(pivot.fields['out'], 3), *fp(pivot_out))
    raw_clocks = entry.words(owner + 0xd0, 11)
    if raw_clocks[5] != leave.fields['e4']:
        raise ValueError(f'line {entry.line}: the owner clock changed during 59a0')
    if device is None:
        raise ValueError(f'line {entry.line}: no complete movement device pre/post states')
    device_address = gate.fields['device']
    flags, divisor = device.fields['flags'], device.fields['divisor']
    old_rate = gate.words(device_address + 0xe8, 1)[0]
    old_phase = gate.words(device_address + 0x9c, 1)[0]
    rate = device.words(device_address + 0xe8, 1)[0]
    phase = device.words(device_address + 0x9c, 1)[0]
    transition_header = [
        entry.fields['clock'], raw_clocks[2], *raw_clocks[8:11], entry.fields['flags'],
        *entry.words(owner + 0x1ec, 2), gate.fields['flag65c'], gate.fields['flag35d'],
        gate.fields['link'], gate.fields['device'], *fp(entry, gate),
        *entry.words(owner + 0x330, 6), *entry.words(owner + 0x20c, 4),
        *entry.words(owner + 0x234, 8), *entry.words(owner + 0x264, 48),
        *entry.words(owner + 0x168, 3), *entry.words(owner + 0x184, 3),
        *entry.words(mesh + 0x1e4, 7), flags, divisor, old_rate, old_phase,
    ]
    transition = struct.pack('<100I', *transition_header)
    observed = struct.pack('<32I', pivot.fields['alpha'], pivot.fields['weight'], *mesh_after,
                           *matrix, rate, phase, *fp(leave, device))
    return (transition, pivot_input, pivot_observed, observed), (entry.fields['caller'], source['row'])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('capture', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    try:
        if (args.capture.resolve() == args.output.resolve()
                or args.output.exists() and args.capture.samefile(args.output)):
            parser.error('output must differ from input')
        calls = full_calls(args.capture.read_text(encoding='utf-8-sig', errors='replace'))
        rows, counts = [], Counter()
        for call in calls:
            buffers, (caller, model_row) = outline(call)
            counts[(f'{caller:05x}', model_row)] += 1
            rows.append((f'{call["IN"].line}:{call["OUT"].line}', *[buffer.hex() for buffer in buffers]))
        if not rows:
            raise ValueError('capture contains no complete transitions with pivot')
        with args.output.open('w', encoding='ascii', newline='\n') as output:
            output.write('# label, 400-byte Control input, pivot input, observed pivot and observed Control output\n')
            output.write('# model captures one author row and its map slice. Empty ST residue and node-valid bytes '
                         'are absent.\n')
            for row in rows:
                output.write('\t'.join(row) + '\n')
        print(dict(counts))
    except (KeyError, ValueError, OSError, struct.error) as error:
        parser.exit(1, f'{error}\n')


if __name__ == '__main__':
    main()
