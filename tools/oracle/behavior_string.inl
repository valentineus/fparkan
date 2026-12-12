namespace behaviorString {

// The original CRT rounds allocations to 16 bytes on its Win32 heap path.
// Both buffers are in the packet so reuse, clearing and the final NUL are visible.
struct Packet {
    struct Field { uint32_t table, capacity, data; } fields[3];
    uint32_t guard, spare, source, freed, requested, order, guard2;
    BYTE input[32], oldData[48], newData[112];
};
static_assert(sizeof(Packet) == 256);
thread_local Packet* active;

LPVOID WINAPI allocate(HANDLE, DWORD flags, SIZE_T size)
{
    active->order = active->order * 10 + (flags ? 9 : 2);
    active->requested = size;
    return active->newData;
}

BOOL WINAPI release(HANDLE, DWORD flags, LPVOID data)
{
    active->order = active->order * 10 + (flags ? 9 : 1);
    active->freed = reinterpret_cast<uint32_t>(data) - reinterpret_cast<uint32_t>(active);
    return TRUE;
}

Status invoke(void* entry, BYTE* memory, BYTE* packet, uint32_t& value)
{
    BYTE* base = memory - 0x59030;
    const auto rva = reinterpret_cast<uint32_t>(entry) - reinterpret_cast<uint32_t>(base);
    if (rva != 0x48ca0 && rva != 0x47430 && rva != 0x47440 && rva != 0x47450) {
        return Status::invalidEntry;
    }
    auto* p = reinterpret_cast<Packet*>(packet);
    auto& field = p->fields[rva == 0x47450 ? 2 : rva == 0x47440 ? 1 : 0];
    const size_t length = strnlen(reinterpret_cast<char*>(p->input), sizeof(p->input));
    if ((field.data && field.data != offsetof(Packet, oldData))
        || (p->source && p->source != offsetof(Packet, input))
        || length == sizeof(p->input) || (length && p->source && !field.data
            && static_cast<int32_t>(field.capacity) >= static_cast<int32_t>(length))
        || p->spare + length + 1 > sizeof(p->newData)) {
        return Status::invalidPacket;
    }
    auto& spare = *reinterpret_cast<uint32_t*>(base + 0x63904);
    auto& heapMode = *reinterpret_cast<uint32_t*>(base + 0x68728);
    auto& allocSlot = *reinterpret_cast<decltype(&allocate)*>(base + 0x59084);
    auto& freeSlot = *reinterpret_cast<decltype(&release)*>(base + 0x59030);
    const auto oldAlloc = allocSlot;
    const auto oldFree = freeSlot;
    const auto oldMode = heapMode;
    const auto oldSpare = spare;
    if (oldSpare != 64) return Status::invalidMemory;
    DWORD protection;
    if (!VirtualProtect(memory, 0x58, PAGE_READWRITE, &protection)) {
        return Status::importProtectionChangeFailed;
    }
    BOOL restored;
    __try {
        active = p;
        allocSlot = allocate;
        freeSlot = release;
        heapMode = 1;
        spare = p->spare;
        if (field.data) field.data += reinterpret_cast<uint32_t>(packet);
        using Assign = uint32_t (__thiscall *)(BYTE*, BYTE*);
        value = reinterpret_cast<Assign>(entry)(packet, p->source ? p->input : nullptr)
            - reinterpret_cast<uint32_t>(packet);
        if (field.data) field.data -= reinterpret_cast<uint32_t>(packet);
    } __finally {
        freeSlot = oldFree;
        allocSlot = oldAlloc;
        heapMode = oldMode;
        spare = oldSpare;
        active = nullptr;
        DWORD ignored;
        restored = VirtualProtect(memory, 0x58, protection, &ignored);
    }
    return restored ? Status::success : Status::importProtectionRestoreFailed;
}

} // namespace behaviorString
