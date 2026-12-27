"""Audit FParkan's unreferenced GOG entries. This never edits the ledgers."""

import argparse
import csv
import hashlib
import re
import struct
from bisect import bisect_right
from collections import Counter, defaultdict
from pathlib import Path
from typing import NamedTuple

import capstone

X86 = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
X86.detail = True
REFERENCE = Path(__file__).resolve().parents[2] / "docs/reference"
PADDING = re.compile(r"(?:cc|90|8bff|8d4900|8d642400|8d9b00000000|8da42400000000)*")


def rows(path):
    with path.open(encoding="utf-8-sig", newline="") as stream:
        data = csv.reader(stream, delimiter="\t")
        next(data)
        yield from data


def rva(value):
    return None if value == "-" else int(value, 16)


def u32(data, offset):
    return struct.unpack_from("<I", data, offset)[0]


class Image(NamedTuple):
    data: bytearray
    base: int
    code: tuple[int, int]
    roots: set[int]
    relocations: set[int]
    extra_directories: list[int]
    pages: set[int]
    header_size: int
    digest: str


def pe32(path, size, digest):
    """Map the exact PE32 sections used by the original entry scan."""
    raw = path.read_bytes()
    if len(raw) != size or hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError(f"{path}: unexpected GOG binary")
    nt = u32(raw, 60)
    opt = nt + 24
    if raw[nt:nt+4] != b"PE\0\0" or raw[opt:opt+2] != b"\x0b\x01":
        raise ValueError(f"{path}: expected PE32")
    image = bytearray(u32(raw, opt + 56))
    header_size = u32(raw, opt + 60)
    image[:header_size] = raw[:header_size]
    sections = nt + 24 + struct.unpack_from("<H", raw, nt + 20)[0]
    code = []
    for i in range(struct.unpack_from("<H", raw, nt + 6)[0]):
        offset = sections + i * 40
        start, length, file_pos = struct.unpack_from("<III", raw, offset + 12)
        image[start:start+length] = raw[file_pos:file_pos+length]
        if u32(raw, offset + 36) & 0x20000000:
            code.append((raw[offset:offset+8].rstrip(b"\0"), start, start + length))
    if len(code) != 1 or code[0][0] != b".text":
        raise ValueError(f"{path}: check executable sections")
    roots = {u32(raw, opt + 16)}
    export = u32(raw, opt + 96)
    if export:
        table = u32(image, export + 28)
        roots.update(u32(image, table + i * 4) for i in range(u32(image, export + 20)))
    # No TLS callbacks or delayed imports in the seven audited images.
    extra = [i for i in (3, 9, 10, 13) if u32(raw, opt + 96 + i * 8)]
    pos, length = struct.unpack_from("<II", raw, opt + 96 + 5 * 8)
    relocations = set()
    pages = set()
    end = pos + length
    while pos < end:
        page, block = struct.unpack_from("<II", image, pos)
        if block < 8 or pos + block > end:
            raise ValueError(f"{path}: invalid relocation block")
        pages.add(pos)
        for (item,) in struct.iter_unpack("<H", image[pos+8:pos+block]):
            if item >> 12 == 3:
                relocations.add(page + (item & 4095))
            elif item >> 12:
                raise ValueError(f"{path}: unexpected relocation type")
        pos += block
    return Image(image, u32(raw, opt + 28), code[0][1:], roots, relocations,
                 extra, pages, header_size, digest)


def possible_edges(pe, wanted):
    """Over-approximate relative branches and unaligned 32-bit values in all sections."""
    image = pe.data
    for pc in range(len(image) - 3):
        value = u32(image, pc)
        if value in wanted:
            yield pc, value, "rva"
        if value - pe.base in wanted:
            yield pc, value - pe.base, "va"
    for pc in range(*pe.code):
        op = image[pc]
        conditional = 0x80 <= op <= 0x8f and image[pc-1] == 0x0f
        if op in (0xe8, 0xe9) or conditional:
            dst = (pc + 5 + u32(image, pc + 1)) & 0xffffffff
            if dst in wanted:
                yield pc - conditional, dst, "rel32"
            if image[pc - conditional - 1] == 0x66:
                dst = (pc + 3 + struct.unpack_from("<h", image, pc + 1)[0]) & 0xffff
                if dst in wanted:
                    yield pc - conditional - 1, dst, "rel16"
        elif op == 0xeb or 0x70 <= op <= 0x7f or 0xe0 <= op <= 0xe3:
            dst = pc + 2 + struct.unpack_from("<b", image, pc + 1)[0]
            if dst in wanted:
                yield pc, dst, "rel8"


def read_flow(work, name, ledger, digest):
    folder = work / "flow"
    hashes = (folder / (name + ".sha256")).read_text(encoding="ascii").lower().split()
    actual = [hashlib.sha256((folder / (name + ext)).read_bytes()).hexdigest()
              for ext in (".bodies", ".edges", ".sites")]
    if hashes != [digest, *actual]:
        raise ValueError(f"{name}: stale or incomplete flow report")
    fresh = {rva(k): int(n) for k, n, *_ in rows(work / "tsv" / (name + ".tsv"))}
    if fresh != {k: row[0] for k, row in ledger.items()}:
        raise ValueError(f"{name}: changed function boundaries")
    bodies = defaultdict(list)
    for k, lo, hi in rows(folder / (name + ".bodies")):
        bodies[rva(k)].append((rva(lo), rva(hi) + 1))
    if {k: sum(y - x for x, y in parts) for k, parts in bodies.items()} != fresh:
        raise ValueError(f"{name}: incomplete function bodies")
    sites = {}
    unresolved = 0
    for pc, n, op, fall, dynamic, targets in rows(folder / (name + ".sites")):
        sites[rva(pc)] = (int(n), op, rva(fall))
        if dynamic == "1" and targets == "0" and op in ("CALL", "JMP"):
            unresolved += 1
    return bodies, sites, rows(folder / (name + ".edges")), unresolved


def check_body(image, lo, end, sites):
    """Confirm each Ghidra instruction boundary with an independent x86 decoder."""
    next_pc = lo
    for pc, size, _, _ in X86.disasm_lite(image[lo:end], lo):
        if pc != next_pc or pc not in sites or size != sites[pc][0]:
            raise ValueError(f"decoder disagreement at {pc:x}")
        next_pc = pc + size
    if next_pc != end:
        raise ValueError(f"undecoded bytes at {next_pc:x}")


def overlap(image, pc, kind, inside, sites):
    """Rule out opcode and operand interpretations only for decoded instructions."""
    start = inside.get(pc)
    if start is None:
        return False
    inst = next(X86.disasm(image[start:start+15], start, 1), None)
    if inst is None or inst.size != sites[start][0]:
        return False
    if kind.startswith("rel"):
        return start != pc
    if inst.disp_size == 4 and start + inst.disp_offset == pc:
        return False
    if inst.imm_size == 4 and start + inst.imm_offset == pc:
        return inst.group(capstone.CS_GRP_BRANCH_RELATIVE)
    return True


def inspect(work, name, ledger, pe, keys, events):
    image = pe.data
    if pe.extra_directories or not pe.relocations:
        raise ValueError(f"{name}: review PE directories and relocation model")
    bodies, sites, refs, unresolved = read_flow(work, name, ledger, pe.digest)
    ends = {pc + n: pc for pc, (n, _, _) in sites.items()}
    boundaries = sorted(ends)
    inside = {i: pc for pc, (n, _, _) in sites.items() for i in range(pc, pc + n)}
    owned = {}
    padding = {}
    reasons = defaultdict(set)
    for k in keys:
        if not any(x <= k < y for x, y in bodies[k]) or k not in sites:
            raise ValueError(f"{name}+{k:x}: missing entry")
        if len(bodies[k]) != 1:
            reasons[k].add("split")
        for lo, end in bodies[k]:
            check_body(image, lo, end, sites)
            if end in ledger and ledger[end][1] == "eh":
                reasons[k].add("handler")
            for i in range(lo, end):
                if i in owned or i not in inside:
                    raise ValueError(f"{name}+{k:x}: overlapping or undecoded body")
                owned[i] = k
        before = bisect_right(boundaries, k) - 1
        if before < 0:
            raise ValueError(f"{name}+{k:x}: check start of code section")
        gap = boundaries[before]
        pc = ends[gap]
        n, op, fall = sites[pc]
        if k - gap > 15 or not PADDING.fullmatch(image[gap:k].hex()):
            reasons[k].add("boundary")
        elif op == "CALL" and fall is None and n == 5 and image[pc] == 0xe8:
            target = ledger.get((gap + u32(image, pc + 1)) & 0xffffffff)
            throws = target and target[3] == "__CxxThrowException@8"
            reasons[k].add("throw" if throws else "boundary")
        elif op not in ("RET", "JMP"):
            reasons[k].add("boundary")
        padding.update(dict.fromkeys(range(gap, k), k))

    wanted = owned | padding

    def record(pc, dst, kind):
        k = wanted.get(dst)
        if k is None or owned.get(pc) == k:
            return
        where = "gap" if dst in padding else "body"
        reasons[k].add(kind)
        events.append((name, hex(k), "-" if pc is None else hex(pc), hex(dst), where, kind))

    for dst in pe.roots:
        record(None, dst, "pe")
    for pc, dst, tag in refs:
        record(rva(pc), rva(dst), tag)
    for pc, (_, _, fall) in sites.items():
        if fall is not None:
            record(pc, fall, "fall")
    for pc, dst, kind in possible_edges(pe, wanted):
        if kind == "va" and pc in pe.relocations:
            kind = "relocated"
        elif kind == "rva" and pc in pe.pages:
            kind = "reloc-page"
        elif pc + 4 <= pe.header_size:
            kind = "header"
        elif overlap(image, pc, kind, inside, sites):
            kind = "encoding"
        record(pc, dst, kind)

    results = []
    for k in sorted(keys):
        flags = reasons[k]
        group = "review"
        if not flags:
            group = "raw-clear"
        elif flags <= {"encoding", "throw", "reloc-page"}:
            group = "decoded"
        parts = ",".join(f"{lo:x}-{end-1:x}" for lo, end in bodies[k])
        results.append((name, hex(k), ledger[k][0], group, parts, ",".join(sorted(flags)) or "-"))
    return results, unresolved


def save(path, header, rows_out):
    with path.open("x", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream, delimiter="\t", lineterminator="\n")
        writer.writerow(header.split())
        writer.writerows(rows_out)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("work", type=Path, help="output of ExportLedger and LedgerFlow")
    parser.add_argument("--game", type=Path, default=Path(r"C:\GOG Games\Parkan - Iron Strategy"))
    parser.add_argument("--ledger", type=Path, default=REFERENCE / "ledger")
    args = parser.parse_args()
    manifest = (REFERENCE / "original-binaries.md").read_text(encoding="utf-8")
    modules = re.findall(r"^\| `([\w.]+)` \| (\d+) \| `([0-9a-f]{64})` \|$", manifest, re.M)
    if not modules or {p.stem for p in args.ledger.glob("*.tsv")} != {m for m, _, _ in modules}:
        raise ValueError("GOG manifest and ledgers disagree")
    report, events = [], []
    for name, size, digest in sorted(modules):
        source = list(rows(args.ledger / (name + ".tsv")))
        ledger = {rva(k): (int(n), cl, status, label) for k, n, label, cl, status, _ in source}
        if len(source) != len(ledger):
            raise ValueError(f"{name}: duplicate entry in ledger")
        pe = pe32(args.game / name, int(size), digest)
        pool = {k for k, (_, cl, s, _) in ledger.items() if cl == "engine" and s == "none"}
        # Recreate the first pass exactly. Operand-size overrides belong to the second pass.
        found = {dst for pc, dst, kind in possible_edges(pe, pool)
                 if pc >= pe.header_size and kind != "rel16"}
        keys = pool - pe.roots - found
        if keys:
            result, count = inspect(args.work, name, ledger, pe, keys, events)
            report.extend(result)
            print(name, len(keys), dict(Counter(row[3] for row in result)), "indirect", count)
    fingerprint = "".join(f"{name}\t{rva(k):x}\n" for name, k, *_ in report)
    print("Candidates", len(report), hashlib.sha256(fingerprint.encode()).hexdigest())
    save(args.work / "incoming.tsv", "module rva source destination region kind", sorted(events))
    save(args.work / "review.tsv", "module rva size group ranges reasons", report)


if __name__ == "__main__":
    main()
