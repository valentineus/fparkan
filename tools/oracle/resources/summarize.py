"""Summarize a native.log of tools/oracle/resources/Capture.ps1.

Usage: python summarize.py native.log summary.txt

Return addresses are mapped to module+RVA with the ModLoad / Unload lines that precede each record
(the parallel loader maps and unmaps throwaway views, so the map changes over time). A ==STR key=text
line belongs to the record before it: its text is stored in that record's fields as '@key' (a repeated
key, as the dir lines of one SetPaths, as '@key#2', '@key#3' and so on).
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
        if kind == 'STR':
            if records and '=' in rest:
                key, text = rest.split('=', 1)
                key, n = '@' + key, 1
                while key + ('#%d' % n if n > 1 else '') in records[-1][2]:
                    n += 1
                records[-1][2][key + ('#%d' % n if n > 1 else '')] = text
            continue
        fields = dict(FIELD.findall(rest))
        dump = []
        while i < len(lines) and re.match(r'^[0-9a-f]{8}  ', lines[i]):
            dump.append(lines[i])
            i += 1
        caller = modules.name(int(fields['ret'], 16)) if 'ret' in fields else None
        records.append((kind, rest, fields, dump, caller))
    return records


RES_KINDS = ('RES_OPEN', 'RES_OPEN_RET', 'RES_NEW', 'RES_RESOLVE', 'RES_RESOLVE_RET', 'RES_EVICT',
             'RES_RELEASE', 'RES_INMEM', 'RES_INMEM_RET', 'RES_COPY', 'RES_GETPATH', 'RES_GETPATH_RET',
             'RES_SETPATHS', 'RES_PATH_RELEASE')
LM_KINDS = ('LM_LOAD', 'LM_RET', 'LM_RELEASE', 'MATMGR_LOAD', 'MATMGR_LOAD_RET', 'MATMGR_OPEN',
            'MATMGR_RELEASE', 'W3D_CLOSE_GAME', 'W3D_CLOSE_13680')
TEX_KINDS = ('WEAR_SET', 'MAT_LOAD', 'MAT_RET', 'TEX_LOAD', 'TEX_RET', 'TEX_SWEEP', 'TEX_CLOSE', 'W3D_OPTS', 'T18')
TEX_SITES = {'4b57': 'not_in_lib', '4bbc': 'reused', '4bd5': 'bad_name', '4ca7': 'new'}
PHASE_KINDS = ('GAME_LOOP', 'GAME_LOOP_END', 'DEMO_END', 'DEMO_RESTART', 'WINDOW_START', 'WINDOW_END',
               'QUIT_ARMED', 'INJECT_QUIT', 'EXIT_PROCESS')
OPEN_SITES = {'11bf8': 'hit', '11cda': 'new', '11ced': 'fail'}
LM_SITES = {'4cf9': 'not_in_lib', '4d5c': 'reused', '4d75': 'bad_name', '4e43': 'new'}


def signed(value):
    value = int(value, 16)
    return value - (1 << 32) if value & 0x80000000 else value


def strings(fields):
    return ''.join(' %s="%s"' % (key[1:], text) for key, text in fields.items() if key.startswith('@'))


def summarize_resources(records, put):
    put('')
    put('# Resource libraries, lightmaps, material managers: record counts')
    counts = collections.Counter(kind for kind, _, _, _, _ in records if kind in RES_KINDS + LM_KINDS + PHASE_KINDS)
    for kind in RES_KINDS + LM_KINDS + PHASE_KINDS:
        put('%7d %s' % (counts[kind], kind))

    # Library names by object, kept in log order: heap addresses are reused after a release, so
    # a name is the one the object had at that point of the run.
    def track_name(names, kind, fields):
        if kind in ('RES_NEW', 'RES_RELEASE', 'RES_EVICT') and '@name' in fields:
            names[fields.get('obj')] = fields['@name']

    names = {}

    put('')
    put('# Resource library timeline (opens, releases, evictions, paths, in order, with game phases)')
    pending = None
    resolved = None
    for kind, rest, fields, dump, caller in records:
        track_name(names, kind, fields)
        if kind == 'RES_OPEN':
            pending = (fields, caller)
            resolved = None
        elif kind == 'RES_RESOLVE_RET':
            resolved = fields.get('@path', '(not found)')
        elif kind == 'RES_OPEN_RET' and pending:
            entry, entry_caller = pending
            site = OPEN_SITES.get(fields.get('site'), fields.get('site'))
            obj = fields.get('eax')
            line = 'open %-4s flags=%s caller=%s obj=%s' % (site, entry.get('flags'), entry_caller, obj)
            if site == 'hit':
                line += ' count=%s keep=%s' % (fields.get('count'), fields.get('keep'))
            line += ' path="%s"' % entry.get('@path', '?')
            if resolved is not None:
                line += ' resolved="%s"' % resolved
            if site == 'hit' and obj in names and names[obj] != entry.get('@path'):
                line += ' name="%s"' % names[obj]
            put(line)
            pending = None
        elif kind == 'RES_NEW':
            put('    new obj=%s count=%s entries=%s base=%s write=%s keep=%s%s' % (
                fields.get('obj'), fields.get('count'), fields.get('entries'), fields.get('base'),
                fields.get('write'), fields.get('keep'), strings(fields)))
        elif kind == 'RES_RELEASE':
            put('release obj=%s count_before=%s keep=%s caller=%s name="%s"' % (
                fields.get('obj'), fields.get('count'), fields.get('keep'), caller,
                fields.get('@name', names.get(fields.get('obj'), '?'))))
        elif kind == 'RES_EVICT':
            put('evict obj=%s idle_ms=%d count=%s caller=%s name="%s"' % (
                fields.get('obj'), int(fields.get('idle', '0')), fields.get('count'), caller,
                fields.get('@name', names.get(fields.get('obj'), '?'))))
        elif kind in ('RES_INMEM', 'RES_INMEM_RET', 'RES_GETPATH', 'RES_GETPATH_RET', 'RES_SETPATHS',
                      'RES_PATH_RELEASE'):
            put('%s %s%s' % (kind, rest, ' caller=%s' % caller if caller else ''))
        elif kind == 'STR':
            pass
        elif kind in PHASE_KINDS or kind in ('W3D_CLOSE_GAME', 'W3D_CLOSE_13680'):
            put('---- %s %s' % (kind, rest))
    # ==STR dir= lines of one SetPaths all land on the same record: list them separately.
    for kind, rest, fields, dump, caller in records:
        if kind == 'RES_SETPATHS':
            put('setpaths %s dirs:%s' % (rest, strings(fields)))

    put('')
    put('# CopyEntry 0x12010 calls per library and caller')
    copies = collections.Counter()
    names = {}
    for kind, rest, fields, dump, caller in records:
        track_name(names, kind, fields)
        if kind == 'RES_COPY':
            copies['lib=%s "%s" caller=%s' % (fields.get('lib'), names.get(fields.get('lib'), '?'), caller)] += 1
    for key, count in sorted(copies.items()):
        put('%7d %s' % (count, key))

    put('')
    put('# Lightmaps and material managers (in order, with game phases)')
    slot_names = {}
    pending = None
    for kind, rest, fields, dump, caller in records:
        if kind == 'LM_LOAD':
            pending = (fields, caller)
        elif kind == 'LM_RET' and pending:
            entry, entry_caller = pending
            index = signed(fields.get('eax', '0'))
            site = LM_SITES.get(fields.get('site'), fields.get('site'))
            line = 'lightmap %-10s idx=%d flags=%s caller=%s name="%s"' % (
                site, index, entry.get('flags'), entry_caller, entry.get('@name', '?'))
            if index >= 0 and 'refs' in fields:
                slot_names[index] = entry.get('@name', '?')
                line += ' refs=%d lib=%s tex=%s slot_flags=%s slots=%d' % (
                    int(fields['refs']), fields.get('lib'), fields.get('tex'),
                    fields.get('flags'), int(fields.get('slots', '0')))
            put(line)
            pending = None
        elif kind == 'LM_RELEASE':
            index = int(fields.get('idx', '0'))
            put('lightmap release idx=%d tex=%s slots=%s mgr=%s caller=%s name="%s"' % (
                index, fields.get('tex'), fields.get('slots'), fields.get('mgr'), caller, slot_names.get(index, '?')))
        elif kind in ('MATMGR_LOAD', 'MATMGR_LOAD_RET', 'MATMGR_OPEN', 'MATMGR_RELEASE'):
            put('%s %s%s%s' % (kind, rest, strings(fields), ' caller=%s' % caller if caller else ''))
        elif kind in PHASE_KINDS or kind in ('W3D_CLOSE_GAME', 'W3D_CLOSE_13680'):
            put('---- %s %s' % (kind, rest))

    put('')
    put('# Wear sets, materials and textures: record counts')
    counts = collections.Counter(kind for kind, _, _, _, _ in records if kind in TEX_KINDS)
    for kind in TEX_KINDS:
        put('%7d %s' % (counts[kind], kind))
    put('')
    put('# Wear sets, materials and textures (in order, with managers and game phases)')
    pending_mat = None
    pending_tex = None
    for kind, rest, fields, dump, caller in records:
        if kind == 'WEAR_SET':
            put('set %s caller=%s' % (rest, caller))
        elif kind == 'MAT_LOAD':
            pending_mat = (fields, caller)
        elif kind == 'MAT_RET' and pending_mat:
            entry, entry_caller = pending_mat
            put('  material site=%s idx=%d mats=%s caller=%s name="%s"' % (
                fields.get('site'), signed(fields.get('eax', '0')), entry.get('mats'), entry_caller,
                entry.get('@name', '?')))
            pending_mat = None
        elif kind == 'TEX_LOAD':
            pending_tex = (fields, caller)
        elif kind == 'TEX_RET' and pending_tex:
            entry, entry_caller = pending_tex
            line = '    texture %-10s idx=%d flags=%s name="%s"' % (
                TEX_SITES.get(fields.get('site'), fields.get('site')), signed(fields.get('eax', '0')),
                entry.get('flags'), entry.get('@name', '?'))
            if 'refs' in fields:
                line += ' refs=%s stamp=%s tex=%s slot_flags=%s slots=%s' % (
                    fields.get('refs'), fields.get('stamp'), fields.get('tex'), fields.get('flags'),
                    fields.get('slots'))
            put(line)
            pending_tex = None
        elif kind in ('TEX_SWEEP', 'TEX_CLOSE', 'W3D_OPTS', 'T18'):
            put('%s %s%s' % (kind, rest, ' caller=%s' % caller if caller else ''))
        elif kind in ('MATMGR_OPEN', 'MATMGR_RELEASE', 'LM_LOAD'):
            put('%s %s%s%s' % (kind, rest, strings(fields), ' caller=%s' % caller if caller else ''))
        elif kind in PHASE_KINDS or kind in ('W3D_CLOSE_GAME', 'W3D_CLOSE_13680'):
            put('---- %s %s' % (kind, rest))

    put('')
    put('# Lightmap loads by name (result sites)')
    by_name = collections.Counter()
    pending = None
    for kind, rest, fields, dump, caller in records:
        if kind == 'LM_LOAD':
            pending = fields
        elif kind == 'LM_RET' and pending:
            by_name['%s flags=%s %s' % (pending.get('@name', '?'), pending.get('flags'),
                                        LM_SITES.get(fields.get('site'), fields.get('site')))] += 1
            pending = None
    for key, count in sorted(by_name.items()):
        put('%7d %s' % (count, key))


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

    summarize_resources(records, put)

    put('')
    put('# Markers')
    for kind, rest, fields, dump, caller in records:
        if kind in ('BATCH_READY', 'ARM', 'ARMED', 'WINDOW_START', 'WINDOW_END', 'QUIT_ARMED', 'INJECT_QUIT',
                    'IRON', 'EXIT_PROCESS', 'UNEXPECTED_BREAK', 'FIRST_CHANCE', 'SECOND_CHANCE', 'UD_DISARM',
                    'LD_SECOND_VIEW', 'EXE', 'W32', 'GAME_LOOP', 'GAME_LOOP_END', 'DEMO_END',
                    'DEMO_RESTART', 'W3D_CLOSE_GAME', 'W3D_CLOSE_13680'):
            put('%s %s' % (kind, rest))
    open(sys.argv[2], 'w', newline='\n').write('\n'.join(out) + '\n')


if __name__ == '__main__':
    main()
