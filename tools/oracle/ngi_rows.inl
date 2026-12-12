namespace ngiRows {

struct Packet {
    uint32_t offset, count, color, seed, index, reply, last, calls, receiver, arg;
    uint32_t status, tags, st[20];
    uint32_t object[34], rows[4][6], records[4][8];
    BYTE pixels[128];
    uint32_t surface, guard[5];
};
static_assert(sizeof(Packet) == 640 && offsetof(Packet, pixels) == 488);

thread_local Packet* active;
thread_local bool invalidLock;

uint32_t __stdcall lock(void* self, void* rect, uint32_t* desc, uint32_t flags, void* event)
{
    auto& p = *active;
    p.calls++;
    p.receiver = reinterpret_cast<uint32_t>(self) - reinterpret_cast<uint32_t>(&p);
    p.arg = flags;
    if (rect || event || desc[0] != 124) invalidLock = true;
    for (int i = 1; i < 31; ++i) if (desc[i]) invalidLock = true;
    desc[9] = p.offset ? reinterpret_cast<uint32_t>(p.pixels) : 0;
    desc[4] = p.count;
    return p.reply;
}

uint32_t __stdcall unlock(void* self, uint32_t arg)
{
    active->calls++;
    active->receiver = reinterpret_cast<uint32_t>(self) - reinterpret_cast<uint32_t>(active);
    active->arg = arg;
    return active->reply;
}

// The native do/while loops require a nonzero count. All effective addresses
// are computed modulo 2^32 before checking them against the pinned buffer.
bool fits(uint32_t offset, uint32_t count)
{
    return count && offset < 128 && count <= (128 - offset) / 2;
}

bool valid(const Packet& p, uint32_t rva)
{
    const auto* obj = p.object;
    if (obj[9] != offsetof(Packet, records) + 32 || obj[25] != offsetof(Packet, rows)
        || (obj[13] && obj[13] != offsetof(Packet, surface))
        || (obj[27] && obj[27] != offsetof(Packet, pixels))) return false;
    if (rva == 0x1d640) return fits(p.offset, p.count);
    if (rva == 0x24bb0) return true;
    if (rva == 0x107b0) {
        // The nested Select may flush with a newly returned pointer and pitch,
        // even when Lock returned a failing HRESULT.
        Packet selected = p;
        selected.index = obj[12];
        if (!obj[27] && obj[13]) {
            selected.object[27] = p.offset;
            selected.object[29] = p.count;
        }
        return valid(selected, 0x10b80);
    }
    if (rva == 0x103f0) {
        // The record storage doubles as sixteen (x,y) pairs. Require a
        // defined minimum vertex, and bound both banks of pending spans.
        if (!obj[27] || obj[30] > 12 || obj[31] > 4 || p.count > 16
            || p.tags != 0xffff) return false;
        for (uint32_t i = 0; i < p.count; ++i) {
            const auto y = p.records[i / 4][(i % 4) * 2 + 1];
            if ((y & 0x7fffffff) >= 0x7f7fffff) return false;
        }
        for (uint32_t i = 0; i < obj[31]; ++i) {
            if (!fits(obj[28] + i * obj[29], obj[30])) return false;
            for (int k = 0; k <= 3; k += 3) {
                const uint32_t l = p.rows[i][k], r = p.rows[i][k + 1];
                if (l == 0x7fffffff && r == 0x80000000) continue;
                if (l > r || r >= obj[30]) return false;
            }
        }
        return true;
    }
    if (rva == 0x25d70 || rva == 0x10ae0) {
        if (rva == 0x10ae0 && (!obj[13] || !obj[27])) return true;
        const auto width = obj[30], height = obj[31];
        if (!width || !height || width > 64 || height > 64) return false;
        // The reverse scalar tail reads and writes one pixel farther right
        // than its forward counterpart, beyond the page for widths 2 and 3.
        const auto extra = p.index && height > 1 && (width == 2 || width == 3);
        for (uint32_t i = 0; i < height; ++i) {
            if (!fits(obj[28] + i * obj[29], width + extra)) return false;
        }
        if (rva == 0x25d70 || !(obj[33] & 255)) return true;
        // The method will also call 0x10740. Validate the pending rows below.
    } else if (rva == 0x10b80) {
        const auto index = static_cast<int32_t>(p.index);
        if (index < -1 && index >= static_cast<int32_t>(obj[10])) return true;
        if ((p.index + 2) * 32 >= sizeof(p.records)) return false;
    } else if (rva != 0x10740 && rva != 0x10a40 && rva != 0x10b30) return false;

    if (rva != 0x10740 && (!obj[13] || !obj[27] || (rva != 0x10a40 && !(obj[33] & 255)))) return true;
    const auto height = static_cast<int32_t>(obj[31]);
    if (!obj[27] || height > 4) return false;
    auto offset = obj[28];
    for (int i = 0; i < height; ++i, offset += obj[29]) {
        if (rva == 0x10a40) {
            if (!fits(offset, obj[30])) return false;
        } else {
            const auto left = p.rows[i][0], right = p.rows[i][1];
            if (static_cast<int32_t>(left) < static_cast<int32_t>(right)
                && !fits(offset + 2 * left, right - left + 1)) return false;
        }
    }
    return true;
}

uint32_t run(void* entry, uint32_t rva, Packet& p)
{
    FLOATING_SAVE_AREA fp = {};
    fp.ControlWord = 0x007f;
    fp.StatusWord = p.status & 0xffff;
    fp.TagWord = p.tags & 0xffff;
    std::memcpy(fp.RegisterArea, p.st, sizeof(p.st));
    auto* obj = p.object;
    auto* vertices = p.records;
    auto* dest = p.pixels + (rva == 0x1d640 ? p.offset : 0);
    if (rva == 0x25d70) dest += p.object[28];
    uint32_t count = p.count, color = p.color, seed = p.seed, index = p.index;
    uint32_t value;
    __asm {
        frstor fp
        mov eax, seed
        mov ecx, obj
        cmp rva, 10740h
        je invokeEntry
        cmp rva, 24bb0h
        je invokeEntry
        cmp rva, 25d70h
        jne notBlur
        push index
        push dword ptr [ecx+7ch]
        push dword ptr [ecx+78h]
        mov edx, [ecx+74h]
        mov ecx, dest
        jmp invokeEntry
    notBlur:
        cmp rva, 103f0h
        jne notPolygon
        push count
        push vertices
        push color
        jmp invokeEntry
    notPolygon:
        cmp rva, 1d640h
        jne textureMethod
        mov ecx, dest
        mov edx, count
        push color
        jmp invokeEntry
    textureMethod:
        cmp rva, 107b0h
        je pushObject
        cmp rva, 10b30h
        je pushObject
        cmp rva, 10a40h
        jne pushIndex
        push color
        jmp pushObject
    pushIndex:
        push index
    pushObject:
        push ecx
    invokeEntry:
        call entry
        mov value, eax
        fnsave fp
        fldcw word ptr fp
    }
    p.status = fp.StatusWord & 0xffff;
    p.tags = fp.TagWord & 0xffff;
    std::memcpy(p.st, fp.RegisterArea, sizeof(p.st));
    return value;
}

Status invoke(void* entry, BYTE* memory, BYTE* packet, uint32_t& value)
{
    auto& p = *reinterpret_cast<Packet*>(packet);
    const auto base = reinterpret_cast<uint32_t>(memory) - 0x3a19c;
    const auto rva = reinterpret_cast<uint32_t>(entry) - base;
    const auto address = reinterpret_cast<uint32_t>(packet);
    if ((address & 3) || !valid(p, rva)) return Status::invalidPacket;

    auto& finish = *reinterpret_cast<uint32_t*>(memory);
    auto& fill = *reinterpret_cast<uint32_t*>(memory + (0x3a364 - 0x3a19c));
    auto& blur = *reinterpret_cast<uint32_t*>(memory + (0x3a368 - 0x3a19c));
    auto& last = *reinterpret_cast<uint32_t*>(memory + (0x3a464 - 0x3a19c));
    const auto oldFinish = finish, oldFill = fill, oldLast = last, oldSurface = p.surface;
    const auto oldBlur = blur, oldTable = p.object[0];
    const int pointers[] = {9, 13, 25, 27};
    uint32_t table[33] = {};
    table[25] = reinterpret_cast<uint32_t>(&lock);
    table[32] = reinterpret_cast<uint32_t>(&unlock);
    __try {
        active = &p;
        invalidLock = false;
        if (rva == 0x107b0) p.object[0] = base + 0x31818;
        p.surface = reinterpret_cast<uint32_t>(table);
        finish = base + 0x24bb0;
        fill = base + 0x1d640;
        blur = base + 0x25d70;
        last = p.last;
        for (auto i : pointers) if (p.object[i]) p.object[i] += address;
        const bool returnsSelf = rva == 0x10a40 && (!p.object[13] || !p.object[27]
            || static_cast<int32_t>(p.object[31]) <= 0);
        // With width 1 the kernel exits before loading EAX. In the method
        // the incoming EAX is the lock pointer, even for a nonzero offset.
        const bool returnsLock = rva == 0x10ae0 && p.object[13] && p.object[27] && p.object[30] == 1;
        value = run(entry, rva, p);
        if (returnsSelf || returnsLock || rva == 0x107b0) value -= address;
        for (auto i : pointers) if (p.object[i]) p.object[i] -= address;
        p.last = last;
    } __finally {
        if (rva == 0x107b0) p.object[0] = oldTable;
        p.surface = oldSurface;
        last = oldLast;
        blur = oldBlur;
        finish = oldFinish;
        fill = oldFill;
        active = nullptr;
    }
    return invalidLock ? Status::invalidPacket : Status::success;
}

} // namespace ngiRows
