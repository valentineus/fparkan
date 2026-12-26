"""Convert local Control+0x15d60 CDB records into the Rust replay table."""

from collections import Counter
import argparse
import csv
from dataclasses import dataclass, field
from pathlib import Path
import re
import struct


MARKER = re.compile(r'(CORRECT_ENTRY|CORRECT_RATE|CORRECT_RETURN|CORRECT_RENDER) (?=tid=[0-9a-f]+\b)')
FIELDS = re.compile(r'(?:\w+=[0-9a-f]+ )+')
MEMORY = re.compile(r'([0-9a-f]{8})  +([0-9a-f]{8}(?: +[0-9a-f]{8}){0,3})\s*')
FPU = re.compile(r'fpcw=([0-9a-fA-F]{4}):.*fpsw=([0-9a-fA-F]{4}):.*fptw=([0-9a-fA-F]{4})')
BASE = re.compile(r'^OFFSET_IMAGE base=([0-9a-f]{8})')


@dataclass
class Record:
    kind: str
    line: int
    image: int
    fields: dict[str, int]
    memory: dict[int, int] = field(default_factory=dict)
    fpu: tuple[int, int, int] | None = None

    def words(self, address, count):
        try:
            return [self.memory[address + 4 * i] for i in range(count)]
        except KeyError as missing:
            raise ValueError(f'line {self.line}: missing address {missing.args[0]:08x}') from missing

    def parse(self, line):
        if match := MEMORY.fullmatch(line):
            address = int(match[1], 16)
            for i, bits in enumerate(match[2].split()):
                pointer = address + i * 4
                value = int(bits, 16)
                if self.memory.setdefault(pointer, value) != value:
                    raise ValueError(f'line {self.line}: conflicting memory at {pointer:08x}')
        if match := FPU.fullmatch(line):
            if self.fpu is not None:
                raise ValueError(f'line {self.line}: duplicate floating-point state')
            self.fpu = tuple(int(bits, 16) for bits in match.groups())


def records(path):
    record = None
    image = 0
    for line, text in enumerate(path.read_text(encoding='utf-8-sig', errors='replace').splitlines(), 1):
        if match := BASE.match(text):
            image = int(match[1], 16)
        markers = list(MARKER.finditer(text))
        if not markers:
            if record is not None:
                record.parse(text)
            continue
        for i, marker in enumerate(markers):
            if record is not None:
                yield record
            end = markers[i + 1].start() if i + 1 < len(markers) else len(text)
            body = text[marker.end():end].strip() + ' '
            match = FIELDS.match(body)
            if match is None:
                raise ValueError(f'line {line}: missing fields')
            fields = {}
            for token in match[0].split():
                name, value = token.split('=')
                if name in fields or len(value) > 8:
                    raise ValueError(f'line {line}: invalid or duplicate field {name}')
                fields[name] = int(value, 16)
            if not image:
                raise ValueError(f'line {line}: missing Control.dll image base')
            record = Record(marker[1], line, image, fields)
            record.parse(body[match.end():].rstrip())
    if record is not None:
        yield record


def f32(value):
    return struct.unpack('<f', struct.pack('<I', value))[0]


def word(value):
    return struct.unpack('<I', struct.pack('<f', value))[0]


def convert(path):
    pending = {}
    counts = Counter()
    outputs = {}
    rows = []
    for record in records(path):
        counts[record.kind] += 1
        fields = record.fields
        thread = fields['tid']
        if record.kind == 'CORRECT_RENDER':
            scene = fields['scene']
            if fields['selector2'] != scene + 0x778:
                raise ValueError(f'line {record.line}: unexpected scene matrix address')
            key = record.image, thread, scene
            if key in outputs:
                prior = outputs[key]
                cache = record.words(fields['selector2'], 16)
                counts['render equals latest publication'] += cache == prior
            continue
        owner = fields['owner']
        key = record.image, thread, owner, fields['e4']
        if record.kind == 'CORRECT_ENTRY':
            if fields['state'] != owner + 0x1b4 or fields['caller'] != record.image + 0x1b44b:
                raise ValueError(f'line {record.line}: unexpected correction state or caller')
            if key in pending:
                raise ValueError(f'line {record.line}: previous correction has no return')
            pending[key] = (record, None)
            continue
        if key not in pending:
            raise ValueError(f'line {record.line}: {record.kind} has no matching entry')
        if record.kind == 'CORRECT_RATE':
            start, old = pending[key]
            if fields['result'] != fields['provider'] + 0xc:
                raise ValueError(f'line {record.line}: unexpected provider result address')
            if old is not None:
                raise ValueError(f'line {record.line}: repeated rate callback')
            pending[key] = start, record
            continue
        start, rate = pending.pop(key)
        if fields['ret'] != start.fields['caller'] or fields['scene'] != start.fields['scene']:
            raise ValueError(f'line {record.line}: return disagrees with entry')
        calls_provider = bool(start.fields['gate_a'] & 0xff) and bool(start.fields['gate_b'] & 0xff)
        if (rate is not None) != calls_provider:
            raise ValueError(f'line {record.line}: missing or unexpected rate callback')
        if start.fpu is None or record.fpu is None or (rate is not None and rate.fpu is None):
            raise ValueError(f'line {record.line}: missing floating-point state')
        cw, entry_sw, entry_tw = start.fpu
        return_cw, return_sw, return_tw = record.fpu
        if rate is not None:
            rate_cw, rate_sw, rate_tw = rate.fpu
            if rate_cw != cw:
                raise ValueError(f'line {rate.line}: floating-point control changed in rate callback')
        else:
            rate_sw, rate_tw = '', ''
        if cw != return_cw:
            raise ValueError(f'line {record.line}: floating-point control changed in correction')
        scene_published = record.words(fields['scene'] + 0x778, 16)
        after_published = record.words(owner + 0x2e4, 16)
        if scene_published != after_published:
            raise ValueError(f'line {record.line}: scene and published matrix disagree')
        outputs[record.image, thread, fields['scene']] = scene_published
        before_acc = start.words(owner + 0x260, 1)[0]
        after_acc = record.words(owner + 0x260, 1)[0]
        if rate is not None and rate.fields['accum'] != before_acc:
            raise ValueError(f'line {rate.line}: rate callback changed the accumulator')
        scale = f32(start.words(start.image + 0x3c018, 1)[0])
        counts['dt equals E8 times caller constant'] += start.fields['dt'] == word(f32(start.fields['e8']) * scale)
        counts['C0 set after scene publication'] += bool(return_sw & 0x100)
        rows.append(dict(
            entry_line=start.line, return_line=record.line, owner=owner, scene=fields['scene'], e4=fields['e4'],
            cw=cw, entry_sw=entry_sw, entry_tw=entry_tw, rate_sw=rate_sw, rate_tw=rate_tw,
            return_sw=return_sw, return_tw=return_tw, gate_a=start.fields['gate_a'],
            gate_b=start.fields['gate_b'], dt=start.fields['dt'],
            coefficient=rate.fields['scalar'] if rate else '',
            normal=start.words(start.image + 0x43b40, 3),
            requested=start.words(start.fields['displacement'], 3), fallback=start.words(start.fields['fallback'], 3),
            before_acc=before_acc, before_saved=start.words(owner + 0x348, 3),
            before_prior=start.words(owner + 0x2a4, 16), before_current=start.words(owner + 0x264, 16),
            before_published=start.words(owner + 0x2e4, 16), after_acc=after_acc,
            after_saved=record.words(owner + 0x348, 3), after_prior=record.words(owner + 0x2a4, 16),
            after_current=record.words(owner + 0x264, 16), after_published=after_published,
            scene_published=scene_published,
        ))
    if pending:
        raise ValueError(f'calls without return: {len(pending)}')
    print(dict(counts))
    return rows


def format_field(key, value):
    if isinstance(value, list):
        return ','.join(f'{bits:08x}' for bits in value)
    if value == '' or key.endswith('line'):
        return value
    return f'{value:08x}'


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('log', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    rows = convert(args.log)
    if not rows:
        raise ValueError('the capture contains no completed correction calls')
    with args.output.open('w', encoding='ascii', newline='') as output:
        writer = csv.DictWriter(output, delimiter='\t', fieldnames=rows[0].keys(), lineterminator='\n')
        writer.writeheader()
        writer.writerows({key: format_field(key, value) for key, value in row.items()} for row in rows)
