namespace ngiTexture {

struct Packet {
    uint32_t arg, caps, minWidth, minHeight, raster, reply, delegated, calls;
    uint32_t receiver, forwarded, out, source, freed, requested, order, guard;
    uint32_t object[24], description[31], guard2, format[17], padding[7];
    uint32_t input[16], records[64];
};
static_assert(sizeof(Packet) == 0x2c0 && offsetof(Packet, records) == 0x1c0);
thread_local Packet* active;

uint32_t __fastcall destroy(void* self, uint32_t, uint32_t deleting)
{
    active->calls++;
    active->receiver = reinterpret_cast<uint32_t>(self) - reinterpret_cast<uint32_t>(active);
    active->forwarded = deleting;
    return active->reply;
}

uint32_t __stdcall release(void* self)
{
    active->calls++;
    active->receiver = reinterpret_cast<uint32_t>(self) - reinterpret_cast<uint32_t>(active);
    return active->reply;
}

uint32_t __fastcall query(void* self, uint32_t id, uint32_t* out)
{
    active->calls++;
    active->receiver = reinterpret_cast<uint32_t>(self) - reinterpret_cast<uint32_t>(active);
    active->forwarded = id;
    *out = active->delegated;
    return active->reply;
}

LPVOID WINAPI allocate(HANDLE, DWORD flags, SIZE_T size)
{
    active->order = active->order * 10 + (flags ? 9 : 2);
    active->requested = size;
    return active->records;
}

BOOL WINAPI deallocate(HANDLE, DWORD flags, LPVOID data)
{
    active->order = active->order * 10 + (flags ? 9 : 1);
    active->freed = reinterpret_cast<uint32_t>(data) - reinterpret_cast<uint32_t>(active);
    return TRUE;
}

// Only the OS allocation boundary is replaced. The CRT still rounds requests.
// Leave room to observe the full first record even for an input count of -1.
Status build(void* entry, BYTE* memory, Packet& p, uint32_t& value)
{
    const auto count = static_cast<int32_t>(p.source ? p.input[1] : p.object[10]);
    if (count < -1 || count > 7 || (p.source && p.source != offsetof(Packet, input))
        || (p.object[9] && p.object[9] != offsetof(Packet, format))) return Status::invalidPacket;
    if (*reinterpret_cast<uint32_t*>(memory + (0x3e604 - 0x31110))) return Status::invalidMemory;
    auto& alloc = *reinterpret_cast<decltype(&allocate)*>(memory);
    auto& freeSlot = *reinterpret_cast<decltype(&deallocate)*>(memory + 4);
    const auto oldAlloc = alloc;
    const auto oldFree = freeSlot;
    DWORD protection;
    if (!VirtualProtect(memory, 8, PAGE_READWRITE, &protection)) return Status::importProtectionChangeFailed;
    BOOL restored;
    __try {
        alloc = allocate;
        freeSlot = deallocate;
        const auto base = reinterpret_cast<uint32_t>(&p);
        if (p.object[9]) p.object[9] += base;
        using Build = uint32_t (__thiscall *)(void*, void*, uint32_t);
        value = reinterpret_cast<Build>(entry)(p.object, p.source ? p.input : nullptr, p.arg) - base;
        p.object[9] -= base;
    } __finally {
        alloc = oldAlloc;
        freeSlot = oldFree;
        DWORD ignored;
        restored = VirtualProtect(memory, 8, protection, &ignored);
    }
    return restored ? Status::success : Status::importProtectionRestoreFailed;
}

Status describe(void* entry, BYTE* base, uint32_t rva, Packet& p, uint32_t& value)
{
    uint32_t renderer[0x49c / 4] = {};
    renderer[0x418 / 4] = p.raster;
    renderer[0x474 / 4] = p.caps;
    renderer[0x494 / 4] = p.minWidth;
    renderer[0x498 / 4] = p.minHeight;
    auto& current = *reinterpret_cast<uint32_t**>(base + 0x3a478);
    const auto saved = current;
    const auto format = p.object[22];
    if (format > 8) return Status::invalidPacket;
    auto* row = base + 0x3447c + format * 0x44;
    BYTE previous[0x44];
    std::memcpy(previous, row, sizeof(previous));
    __try {
        current = renderer;
        std::memcpy(row, p.format, sizeof(previous));
        using Fast = uint32_t (__fastcall *)(void*, void*);
        using This = uint32_t (__thiscall *)(void*, void*);
        if (rva == 0x101f0) value = reinterpret_cast<This>(entry)(p.object, p.description);
        else value = reinterpret_cast<Fast>(entry)(p.object, p.description);
        std::memcpy(p.format, row, sizeof(previous));
        p.raster = renderer[0x418 / 4];
        p.caps = renderer[0x474 / 4];
        p.minWidth = renderer[0x494 / 4];
        p.minHeight = renderer[0x498 / 4];
    } __finally {
        current = saved;
        std::memcpy(row, previous, sizeof(previous));
    }
    return Status::success;
}

// Replace only the outgoing virtual calls. Record the receiver and arguments.
Status dispatch(void* entry, uint32_t rva, Packet& p, uint32_t& value)
{
    auto* obj = p.object;
    const auto base = reinterpret_cast<uint32_t>(&p);
    uint32_t table[15] = {};
    const auto vt = reinterpret_cast<uint32_t>(table);
    if (rva == 0x10120) {
        table[14] = reinterpret_cast<uint32_t>(&destroy);
        const auto old = obj[0];
        obj[0] = vt;
        value = reinterpret_cast<uint32_t (__thiscall *)(void*)>(entry)(obj);
        obj[0] = old;
        return Status::success;
    }
    const bool querying = rva == 0x10140;
    auto& target = obj[querying ? 11 : 13];
    if (target && target != offsetof(Packet, padding)) return Status::invalidPacket;
    table[0] = reinterpret_cast<uint32_t>(&query);
    table[2] = reinterpret_cast<uint32_t>(&release);
    const auto old = p.padding[0];
    p.padding[0] = vt;
    if (target) target += base;
    if (querying) {
        using Query = uint32_t (__fastcall *)(void*, uint32_t, uint32_t*);
        value = reinterpret_cast<Query>(entry)(obj, p.arg, &p.out);
        if (p.arg == 0 || p.arg == 0x102) p.out -= base;
    } else {
        value = reinterpret_cast<uint32_t (__thiscall *)(void*)>(entry)(obj);
    }
    if (target) target -= base;
    p.padding[0] = old;
    return Status::success;
}

Status invoke(void* entry, BYTE* memory, BYTE* packet, uint32_t& value)
{
    auto* base = memory - 0x31110;
    const auto rva = reinterpret_cast<uint32_t>(entry) - reinterpret_cast<uint32_t>(base);
    auto& p = *reinterpret_cast<Packet*>(packet);
    active = &p;
    using Fast = uint32_t (__fastcall *)(void*, uint32_t);
    using Set = uint32_t (__stdcall *)(void*, uint32_t);
    switch (rva) {
    case 0xff60: return build(entry, memory, p, value);
    case 0x10090: case 0x101f0: case 0x10290: return describe(entry, base, rva, p, value);
    case 0x10100: case 0x10120: case 0x10140: return dispatch(entry, rva, p, value);
    case 0x101d0: value = reinterpret_cast<Set>(entry)(p.object, p.arg); break;
    case 0xf580: case 0x100f0: case 0x10180: case 0x10190: case 0x101a0: case 0x101c0: case 0x10bf0:
        value = reinterpret_cast<Fast>(entry)(p.object, p.arg);
        break;
    default: return Status::invalidEntry;
    }
    return Status::success;
}

} // namespace ngiTexture
