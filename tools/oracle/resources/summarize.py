"""Summarize a native.log of tools/oracle/resources/Capture.ps1.

Usage: python summarize.py native.log summary.txt

Return addresses are mapped to module+RVA with the ModLoad / Unload lines that precede each record
(the parallel loader maps and unmaps throwaway views, so the map changes over time).
"""
import collections
import re
import sys

MODLOAD = re.compile(r'^ModLoad: ([0-9a-f]{8}) ([0-9a-f]{8})\s+(.*)$')
UNLOAD = re.compile(r'^Unload module (.*) at ([0-9a-f]{8})', re.I)
RECORD = re.compile(r'^==([A-Z0-9_]+)(?: (.*))?$')
FIELD = re.compile(r'([A-Za-z0-9_]+)=([0-9a-fA-F]+)')


class Modules:
    def __init__(self):
        self.live = {}

    def load(self, base, end, path):
        name = path.replace('/', '\\').split('\\')[-1]
        for b in [b for b, (e, _) in self.live.items() if b < end and base < e]:
            del self.live[b]
        self.live[base] = (end, name)

    def unload(self, base):
        self.live.pop(base, None)

    def name(self, address):
        for base, (end, name) in self.live.items():
            if base <= address < end:
                return '%s+0x%x' % (name, address - base)
        return '0x%08x' % address


def parse(path):
    modules = Modules()
    records = []
    text = open(path, encoding='latin-1').read()
    # The first output of a newly loaded module's symbols can split a record between its fields.
    text = re.sub(r'\*\*\* WARNING: Unable to verify checksum for [^\n]+\n', '', text)
    lines = text.splitlines()
    i = 0
    while i < len(lines):
        line = lines[i]
        i += 1
        if re.match(r'^\d+:\d+> ', line):
            continue
        m = MODLOAD.match(line)
        if m:
            modules.load(int(m.group(1), 16), int(m.group(2), 16), m.group(3))
            continue
        m = UNLOAD.match(line)
        if m:
            modules.unload(int(m.group(2), 16))
            continue
        m = RECORD.match(line)
        if not m:
            continue
        kind, rest = m.group(1), m.group(2) or ''
        fields = dict(FIELD.findall(rest))
        dump = []
        while i < len(lines) and re.match(r'^[0-9a-f]{8}  ', lines[i]):
            dump.append(lines[i])
            i += 1
        caller = modules.name(int(fields['ret'], 16)) if 'ret' in fields else None
        records.append((kind, rest, fields, dump, caller))
    return records


def main():
    records = parse(sys.argv[1])
    out = []
    put = out.append

    put('# Resource creation slots (in order)')
    sites = collections.OrderedDict()
    pending = None
    for kind, rest, fields, dump, caller in records:
        if kind in ('S38', 'S70', 'S3C', 'S58', 'S24'):
            pending = [kind, rest, caller, dump]
            sites.setdefault((kind, caller), 0)
            sites[(kind, caller)] += 1
        elif kind in ('S38_RET', 'S70_RET', 'S3C_RET', 'S58_RET', 'S24_RET') and pending:
            put('%s %s caller=%s -> %s' % (pending[0], pending[1], pending[2], rest))
            for d in pending[3][:2]:
                put('    ' + d)
            pending = None
    put('')
    put('# Calls per caller site')
    for (kind, caller), count in sites.items():
        put('%s %s %d' % (kind, caller, count))

    put('')
    put('# 0xf9b0 Lock results by surface shape')
    shapes = collections.Counter()
    last = None
    for kind, rest, fields, dump, caller in records:
        if kind == 'F9B0_LOCK':
            last = fields
        elif kind == 'F9B0_PF' and last:
            key = 'hr=%s w=%d h=%d pitch=%d bpp=%d r=%s g=%s b=%s a=%s lp_null=%s' % (
                last['hr'], int(last['w']), int(last['h']), int(last['pitch']), int(fields['bpp']),
                fields['r'], fields['g'], fields['b'], fields['a'], last['lp'] == '00000000')
            shapes[key] += 1
            last = None
    for key, count in sorted(shapes.items()):
        put('%5d %s' % (count, key))
    put('')
    put('# 0xf9b0 GetAttachedSurface results (left=1 is after the last level)')
    gas = collections.Counter()
    for kind, rest, fields, dump, caller in records:
        if kind == 'F9B0_GAS':
            gas['left=%d hr=%s out_null=%s' % (int(fields['left']), fields['hr'], fields['out'] == '00000000')] += 1
    for key, count in sorted(gas.items()):
        put('%5d %s' % (count, key))
    put('')
    put('# 0xf9b0 callers and drv474')
    f9 = collections.Counter()
    for kind, rest, fields, dump, caller in records:
        if kind == 'F9B0':
            f9['caller=%s drv474=%s' % (caller, fields.get('drv474'))] += 1
    for key, count in sorted(f9.items()):
        put('%5d %s' % (count, key))

    put('')
    put('# 0x107b0 locks')
    for kind, rest, fields, dump, caller in records:
        if kind in ('107B0_LOCK', '107B0_PF'):
            put('%s %s%s' % (kind, rest, ' caller=%s' % caller if caller else ''))

    put('')
    put('# State snapshots')
    for kind, rest, fields, dump, caller in records:
        if kind.startswith(('STATE', 'DISPATCH', 'ROW_FLAGS', 'GLOBALS', 'DRIVER', 'RENDERER', 'CTOR_DONE')):
            put('%s %s' % (kind, rest))
            for d in dump:
                put('    ' + d)

    put('')
    put('# Frame window: entry callers and device call counts')
    entries = collections.Counter()
    calls = collections.Counter()
    for kind, rest, fields, dump, caller in records:
        if caller and kind in ('BIND', 'STAGES', 'BLEND', 'SETRS', 'DRAWVB', 'VIEW', 'DRAW20', 'DRAW7740',
                               'DRAW7B40', 'WORLD', 'LIGHT', 'CLEAR', 'BEGINSCENE', 'ENDSCENE', 'PRESENT'):
            entries['%s %s' % (kind, caller)] += 1
        if kind == 'D3D':
            calls[rest.split(' ')[0]] += 1
    for key, count in sorted(entries.items()):
        put('%5d %s' % (count, key))
    for key, count in sorted(calls.items()):
        put('%5d %s' % (count, key))

    put('')
    put('# Markers')
    for kind, rest, fields, dump, caller in records:
        if kind in ('BATCH_READY', 'ARM', 'ARMED', 'WINDOW_START', 'WINDOW_END', 'QUIT_ARMED', 'INJECT_QUIT',
                    'IRON', 'EXIT_PROCESS', 'UNEXPECTED_BREAK', 'FIRST_CHANCE', 'SECOND_CHANCE', 'UD_DISARM',
                    'LD_SECOND_VIEW', 'EXE', 'W32'):
            put('%s %s' % (kind, rest))
    open(sys.argv[2], 'w', newline='\n').write('\n'.join(out) + '\n')


if __name__ == '__main__':
    main()
