// Ngi32.dll g_FastProc entries (x87 and SSE). Pointer fields are byte offsets into
// the 16-aligned buffer. The x87 image crosses the call in FNSAVE format.
namespace ngiFast {

using Word = uint32_t;
constexpr Word cellRva = 0x3722c;
constexpr Word bufferSize = 512;

struct alignas(16) Packet {
    Word method, ecx, edx, args[4], csr, eax, cell, status, tags;
    BYTE st[80];
    BYTE buffer[bufferSize];
};
static_assert(sizeof(Packet) == 640 && offsetof(Packet, buffer) == 128);

bool fits(Word offset, Word size, Word align)
{
    return offset <= bufferSize && size <= bufferSize - offset && offset % align == 0;
}

// `count` vec3 elements at `stride`. The loop never runs for count 0.
bool fitsArray(Word offset, Word stride, Word count)
{
    return count <= 16 && stride >= 12 && stride <= 64 && stride % 4 == 0
        && fits(offset, count ? (count - 1) * stride + 12 : 0, 4);
}

bool unused(const Packet& p, Word first)
{
    for (Word i = first; i < 4; ++i)
        if (p.args[i]) return false;
    return true;
}

// MOVAPS and MULPS memory operands need 16-byte alignment.
bool validOperands(const Packet& p)
{
    const auto* a = p.args;
    switch (p.method) {
    case 0x14330:
        return fits(p.ecx, 16, 1) && fits(p.edx, 44, 1) && unused(p, 0);
    case 0x1c540:
        return fits(p.ecx, 64, 4) && fits(p.edx, 48, 4) && fits(a[0], 48, 4) && unused(p, 1);
    case 0x1c620:
        return fits(p.ecx, 64, 16) && fits(p.edx, 48, 4) && fits(a[0], 48, 16) && unused(p, 1);
    case 0x1ca00:
        return fits(p.ecx, 48, 16) && fits(p.edx, 12, 4) && unused(p, 0);
    case 0x1cad0:
    case 0x1cf50:
        return fits(p.ecx, 48, 16) && fits(p.edx, 12, 4) && fits(a[0], 12, 4) && unused(p, 1);
    case 0x1cd70:
        return fitsArray(p.ecx, a[2], a[3]) && fits(p.edx, 48, 16) && fits(a[0], 12, 4)
            && fitsArray(a[1], a[2], a[3]);
    case 0x1d280:
        return fitsArray(p.ecx, a[1], a[2]) && fits(p.edx, 48, 16) && fitsArray(a[0], a[1], a[2])
            && unused(p, 3);
    case 0x1d6f0:
    case 0x1df50:
        return fits(p.ecx, 12, 4) && !p.edx && unused(p, 0);
    case 0x15d80:
        return fits(p.ecx, 16, 1) && fits(p.edx, 16, 1) && fits(a[0], 16, 1) && unused(p, 2);
    case 0x17d70:
    case 0x1d830:
        return fits(p.ecx, 16, 4) && fits(p.edx, 64, 4) && unused(p, 0);
    case 0x1d8f0:
        return fits(p.ecx, 8, 4) && fits(p.edx, 16, 16) && fits(a[0], 16, 16) && unused(p, 1);
    case 0x23fc0:
    case 0x240a0:
        // x87 memory operands may be unaligned and overlap.
        return fits(p.ecx, 48, 1) && fits(p.edx, 12, 1) && unused(p, 0);
    case 0x1dbf0:
        return fits(p.ecx, 48, 4) && fits(p.edx, 12, 4) && unused(p, 0);
    case 0x1dc70:
        return fits(p.ecx, 48, 16) && fits(p.edx, 12, 4) && unused(p, 0);
    case 0x1dff0:
        return fits(p.ecx, 64, 4) && fits(p.edx, 64, 4) && unused(p, 0);
    case 0x1e5d0: {
        // A zero count with an unaligned destination copies until it faults.
        if (p.ecx || p.edx || a[0] > bufferSize || a[1] > bufferSize) return false;
        const auto target = a[0] + a[1];
        return fits(target, a[3], 1) && fits(a[2], a[3], 1) && (a[3] || !(target & 7));
    }
    default:
        return false;
    }
}

bool valid(const Packet& p)
{
    // An x87 status with ES or B set would fault at the first waiting instruction.
    const auto mode = p.csr & ~0x3fu;
    return (mode == 0x1f80 || mode == 0x9f80) && !(p.status & 0xffff8080) && !(p.tags & 0xffff0000)
        && validOperands(p);
}

// Stack arguments pushed by the caller and the pointer arguments among them.
Word stackArgs(Word method, Word& pointers)
{
    switch (method) {
    case 0x15d80:
        pointers = 1;
        return 2;
    case 0x1c540: case 0x1c620: case 0x1cad0: case 0x1cf50: case 0x1d8f0:
        pointers = 1;
        return 1;
    case 0x1cd70:
        pointers = 3;
        return 4;
    case 0x1d280:
        pointers = 1;
        return 3;
    case 0x1e5d0:
        pointers = 5;
        return 4;
    default:
        pointers = 0;
        return 0;
    }
}

Status invoke(void* entry, BYTE* memory, BYTE* packet, Word& value)
{
    alignas(16) Packet p;
    std::memcpy(&p, packet, sizeof(p));
    const auto base = reinterpret_cast<Word>(memory) - cellRva;
    if (reinterpret_cast<Word>(entry) - base != p.method || !valid(p)) return Status::invalidPacket;

    const auto buffer = reinterpret_cast<Word>(p.buffer);
    Word pointers;
    const Word count = stackArgs(p.method, pointers);
    Word args[4];
    for (Word i = 0; i < 4; ++i)
        args[i] = p.args[i] + ((pointers >> i & 1) ? buffer : 0);
    const Word* stack = args;
    const Word first = p.method == 0x1e5d0 ? 0 : buffer + p.ecx;
    const Word second = p.method == 0x1e5d0 ? 0 : buffer + p.edx;

    FLOATING_SAVE_AREA fp = {};
    fp.ControlWord = 0x7f;
    fp.StatusWord = p.status;
    fp.TagWord = p.tags;
    std::memcpy(fp.RegisterArea, p.st, sizeof(p.st));
    auto& cell = *reinterpret_cast<Word*>(memory);
    const auto oldCell = cell;
    Word oldTable[128];
    auto table = reinterpret_cast<Word*>(base + 0x39df8);
    if (p.method == 0x14330) {
        std::memcpy(oldTable, table, sizeof(oldTable));
        normal::seed(reinterpret_cast<void*>(base + 0x2ec0), 0, 0);
    }
    cell = p.cell;
    Word csr = p.csr, eax_, moved;
    // Nothing may touch x87 or MXCSR between the image load and the call.
    __asm {
        mov esi, esp
        mov edi, stack
        mov eax, count
    push_next:
        test eax, eax
        jz call_entry
        dec eax
        push dword ptr [edi + eax*4]
        jmp push_next
    call_entry:
        ldmxcsr csr
        frstor fp
        mov ecx, first
        mov edx, second
        call entry
        mov edx, esp
        mov esp, esi
        sub edx, esi
        mov moved, edx
        mov eax_, eax
        stmxcsr csr
        fnsave fp
        fldcw word ptr fp
    }
    p.cell = cell;
    cell = oldCell;
    if (p.method == 0x14330) std::memcpy(table, oldTable, sizeof(oldTable));
    if (moved) return Status::invalidEntry;

    switch (p.method) {
    case 0x17d70: case 0x1c540: case 0x1c620: case 0x1cd70: case 0x1d280: case 0x1dff0: case 0x1e5d0:
    case 0x23fc0: case 0x240a0:
        value = eax_;
        break;
    case 0x15d80: case 0x1d8f0:
        value = eax_ - buffer;
        break;
    default:
        value = 0;
    }
    p.csr = csr;
    p.eax = value;
    p.status = fp.StatusWord & 0xffff;
    p.tags = fp.TagWord & 0xffff;
    std::memcpy(p.st, fp.RegisterArea, sizeof(p.st));
    std::memcpy(packet, &p, sizeof(p));
    return Status::success;
}

} // namespace ngiFast
