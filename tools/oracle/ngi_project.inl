namespace ngiProject {

using Word = uint32_t;

bool validCsr(Word csr)
{
    const auto mode = csr & ~0x3fu;
    return mode == 0x1f80 || mode == 0x9f80;
}

Status threePointers(void* entry, Word rva, BYTE* packet, Word length, Word& value)
{
    struct alignas(16) Product {
        Word dst, left, right, method, csr, eax, after, pattern;
        BYTE buffer[256];
    } p;
    if (length != sizeof(p)) return Status::invalidPacket;
    std::memcpy(&p, packet, sizeof(p));
    const auto limit = rva == 0x1d980 ? 240u : 192u;
    if (p.method != rva || !validCsr(p.csr) || p.dst > limit || p.left > limit || p.right > limit
        || (rva == 0x1d980 && (p.dst & 15))
        || (rva == 0x1dac0 && ((p.dst | p.left | p.right) & 15))) return Status::invalidPacket;
    using Method = BYTE* (__fastcall*)(BYTE*, BYTE*, BYTE*);
    auto csr = p.csr;
    __asm ldmxcsr csr
    const auto result = reinterpret_cast<Method>(entry)(
        p.buffer + p.dst, p.buffer + p.left, p.buffer + p.right);
    __asm stmxcsr csr
    p.after = csr;
    value = p.eax = reinterpret_cast<Word>(result) - reinterpret_cast<Word>(p.buffer);
    std::memcpy(packet, &p, sizeof(p));
    return Status::success;
}

struct Packet {
    Word count, indexCount, color, stride, start, csr, flag, world, guard[2];
    Word status, tags, st[20];
    Word object[34], rows[4][6], matrix[16], transform[16];
    BYTE pixels[128], padding[24], vertices[128];
    Word points[8][2];
    uint16_t indices[16];
};
static_assert(sizeof(Packet) == 864 && offsetof(Packet, points) == 768);

bool valid(const Packet& p)
{
    const auto* o = p.object;
    if (!validCsr(p.csr) || p.tags != 0xffff || p.count > 8 || p.indexCount > 15
        || o[26] > 8 || o[24] != (o[26] ? offsetof(Packet, points) : 0)
        || o[25] != offsetof(Packet, rows) || (o[27] && o[27] != offsetof(Packet, pixels))
        || (p.world && p.world != offsetof(Packet, transform))) return false;
    if (!o[13] || !o[27]) return true;
    for (Word i = 0; i < p.count; ++i)
        if (p.start + i * p.stride > sizeof(p.vertices) - 12) return false;
    if (!p.indexCount) return true;
    if (o[30] > 16 || !o[30] || o[31] > 4 || !o[31]) return false;
    for (Word i = 0; i < (p.indexCount + 2) / 3 * 3; ++i)
        if (p.indices[i] >= p.count) return false;
    for (Word i = 0; i < o[31]; ++i) {
        if (!ngiRows::fits(o[28] + i * o[29], o[30])) return false;
        for (int k = 0; k <= 3; k += 3) {
            const auto l = p.rows[i][k], r = p.rows[i][k + 1];
            if (l == 0x7fffffff && r == 0x80000000) continue;
            if (l > r || r >= o[30]) return false;
        }
    }
    return true;
}

Word draw(void* entry, Packet& p)
{
    FLOATING_SAVE_AREA fp = {};
    fp.ControlWord = 0x7f;
    fp.StatusWord = p.status & 0xffff;
    fp.TagWord = p.tags;
    std::memcpy(fp.RegisterArea, p.st, sizeof(p.st));
    Word csr = p.csr;
    Word source[] = {reinterpret_cast<Word>(p.vertices) + p.start, p.stride};
    using Project = Word (__stdcall*)(Word*, Word, Word*, Word*, Word, uint16_t*, Word);
    __asm {
        ldmxcsr csr
        frstor fp
    }
    const auto eax = reinterpret_cast<Project>(entry)(
        p.object, p.color, p.matrix, source, p.count, p.indices, p.indexCount);
    __asm {
        stmxcsr csr
        fnsave fp
        fldcw word ptr fp
    }
    p.csr = csr;
    p.status = fp.StatusWord & 0xffff;
    p.tags = fp.TagWord & 0xffff;
    std::memcpy(p.st, fp.RegisterArea, sizeof(p.st));
    return eax;
}

// The surface owns a CRT allocation. The native method may free it and
// allocate a new one, so never pass the address of the pinned points array.
Status project(void* entry, Word base, Packet& p, Word& value)
{
    using Alloc = void* (__cdecl*)(Word);
    using Free = void (__cdecl*)(void*);
    auto* o = p.object;
    Word parent[0x894 / 4] = {}, table[27] = {};
    table[26] = base + 0x8660;
    parent[0] = reinterpret_cast<Word>(table);
    parent[0x890 / 4] = p.flag;
    parent[0x7f0 / 4] = p.world ? reinterpret_cast<Word>(p.transform) : 0;
    const auto oldParent = o[11];
    const auto address = reinterpret_cast<Word>(&p);
    if (o[26]) {
        auto* previous = reinterpret_cast<Alloc>(base + 0x2a8b0)(o[26] * 8);
        if (!previous) return Status::invalidMemory;
        std::memcpy(previous, p.points, o[26] * 8);
        o[24] = reinterpret_cast<Word>(previous);
    }
    o[11] = reinterpret_cast<Word>(parent);
    o[25] += address;
    if (o[27]) o[27] += address;
    value = draw(entry, p);
    if (o[27]) o[27] -= address;
    o[25] -= address;
    o[11] = oldParent;
    if (o[24]) {
        auto* current = reinterpret_cast<void*>(o[24]);
        if (o[26] <= 8) std::memcpy(p.points, current, o[26] * 8);
        reinterpret_cast<Free>(base + 0x2a78a)(current);
        o[24] = offsetof(Packet, points);
    }
    return o[26] <= 8 ? Status::success : Status::invalidPacket;
}

// 0x103f0 only initializes its first-vertex index after a strict Y minimum.
// Ask the DLL for the projected Y values without submitting any faces.
bool hasMinima(void* entry, Word base, const Packet& p)
{
    if (!p.object[13] || !p.object[27] || !p.indexCount) return true;
    alignas(16) Packet probe = p;
    probe.indexCount = 0;
    Word ignored;
    if (project(entry, base, probe, ignored) != Status::success) return false;
    for (Word i = 0; i < p.indexCount; i += 3) {
        bool found = false;
        for (Word j = 0; j < 3; ++j) {
            const auto y = probe.points[p.indices[i + j]][1];
            if ((y & 0x7fffffff) < 0x7f7fffff) found = true;
        }
        if (!found) return false;
    }
    return true;
}

Status invoke(void* entry, BYTE* memory, BYTE* packet, Word length, Word& value)
{
    const auto base = reinterpret_cast<Word>(memory) - 0x3a0b4;
    const auto rva = reinterpret_cast<Word>(entry) - base;
    if (rva == 0x1d980 || rva == 0x1d9a0 || rva == 0x1dac0)
        return threePointers(entry, rva, packet, length, value);
    if (rva == 0x8660 && length == 0x898) {
        value = reinterpret_cast<Word (__stdcall*)(BYTE*)>(entry)(packet);
        return Status::success;
    }
    alignas(16) Packet p;
    if (rva != 0x10820 || length != sizeof(p)) return Status::invalidPacket;
    std::memcpy(&p, packet, sizeof(p));
    if (!valid(p)) return Status::invalidPacket;
    auto& product = *reinterpret_cast<Word*>(memory);
    auto& finish = *reinterpret_cast<Word*>(base + 0x3a19c);
    auto& fill = *reinterpret_cast<Word*>(base + 0x3a364);
    const auto oldProduct = product, oldFinish = finish, oldFill = fill;
    Status status = Status::invalidPacket;
    __try {
        product = base + 0x1d9a0;
        finish = base + 0x24bb0;
        fill = base + 0x1d640;
        if (hasMinima(entry, base, p)) status = project(entry, base, p, value);
    } __finally {
        product = oldProduct;
        finish = oldFinish;
        fill = oldFill;
    }
    std::memcpy(packet, &p, sizeof(p));
    return status;
}

} // namespace ngiProject
