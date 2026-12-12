namespace exitList {

// Offsets into this packet stand for heap pointers. Callback and vtable
// addresses written by the image are compared at its preferred base.
struct Packet {
    uint32_t guard, object[2], guard2;
    uint32_t end, begin, callback, growTo;
    uint32_t calls, requested, capacity, padding[5];
    BYTE original[32], moved[32];
};
static_assert(sizeof(Packet) == 128);
thread_local Packet* active;

SIZE_T WINAPI size(HANDLE, DWORD flags, LPCVOID data)
{
    active->calls = active->calls * 10 + (!flags && data == active->original ? 1 : 9);
    return active->capacity;
}

LPVOID WINAPI grow(HANDLE, DWORD flags, LPVOID data, SIZE_T bytes)
{
    active->calls = active->calls * 10 + (!flags && data == active->original ? 2 : 9);
    active->requested = bytes;
    if (!active->growTo) return nullptr;
    if (active->growTo == offsetof(Packet, original)) return active->original;
    std::memcpy(active->moved, active->original, active->capacity);
    return active->moved;
}

Status invoke(void* entry, BYTE* text, uint32_t capacity, BYTE* packet, uint32_t& value)
{
    BYTE* base = text - 0x1000;
    const auto rva = reinterpret_cast<uint32_t>(entry) - reinterpret_cast<uint32_t>(base);
    const bool wizard = rva == 0x418b || rva == 0x41f8 || (rva >= 0x13c0 && rva <= 0x1410);
    const bool direct = rva == 0x78d7 || rva == 0x7944 || rva == 0x418b || rva == 0x41f8;
    const bool slot = rva == 0x4a20 || rva == 0x13f0;
    const bool init = rva == 0x5d10 || rva == 0x6640 || rva == 0x13d0;
    const bool cleanup = rva == 0x4a30 || rva == 0x5d40 || rva == 0x6670 || rva == 0x1410;
    const bool startup = rva == 0x4a00 || rva == 0x5d00 || rva == 0x6630 || rva == 0x13c0;
    const bool registration = rva == 0x5d30 || rva == 0x6660 || rva == 0x1400;
    if (!direct && !slot && !init && !cleanup && !startup && !registration) return Status::invalidEntry;
    if (capacity < (wizard ? 0x11b7cu : 0x12bb8u) - 0x1000) return Status::invalidMemory;
    auto* p = reinterpret_cast<Packet*>(packet);
    if (p->begin != offsetof(Packet, original) || p->end < p->begin || p->end > p->begin + 16
        || (p->end & 3) || p->capacity != 16 || (p->growTo && p->growTo != offsetof(Packet, original)
            && p->growTo != offsetof(Packet, moved))) return Status::invalidPacket;

    BYTE* object = base + (wizard ? 0x10380 : rva < 0x5d00 ? 0x110c0 : rva < 0x6630 ? 0x11258 : 0x114c8);
    const uint32_t tableRva = wizard ? 0xc15c : 0xe28c;
    auto** table = reinterpret_cast<void**>(base + tableRva);
    if (slot && (*table != entry || p->object[0] != 0x10000000u + tableRva)) return Status::invalidEntry;
    auto** list = reinterpret_cast<BYTE**>(base + (wizard ? 0x11b74 : 0x12bb0));
    // DONT_RESOLVE_DLL_REFERENCES leaves the small-block heap and new handler disabled.
    if (*reinterpret_cast<uint32_t*>(base + (wizard ? 0x11b68 : 0x12a98))
        || *reinterpret_cast<uint32_t*>(base + (wizard ? 0x107ac : 0x117b4))) return Status::invalidMemory;
    auto& sizeSlot = *reinterpret_cast<decltype(&size)*>(base + (wizard ? 0xc03c : 0xe050));
    auto& growSlot = *reinterpret_cast<decltype(&grow)*>(base + (wizard ? 0xc028 : 0xe040));
    const auto savedSize = sizeSlot;
    const auto savedGrow = growSlot;
    BYTE savedObject[16], savedList[8];
    std::memcpy(savedObject, object - 4, 16);
    std::memcpy(savedList, list, 8);
    DWORD protection;
    if (!VirtualProtect(&growSlot, 24, PAGE_READWRITE, &protection)) {
        return Status::importProtectionChangeFailed;
    }
    BOOL restored;
    __try {
        active = p;
        sizeSlot = size;
        growSlot = grow;
        list[0] = packet + p->end;
        list[1] = p->original;
        std::memcpy(object - 4, packet, 16);
        const auto delta = reinterpret_cast<uint32_t>(base) - 0x10000000u;
        if (direct) {
            value = reinterpret_cast<uint32_t (__cdecl *)(uint32_t)>(entry)(p->callback);
        } else if (slot) {
            std::memcpy(object, &table, 4);
            value = reinterpret_cast<uint32_t (__thiscall *)(BYTE*)>(*table)(object);
        } else if (init || cleanup) {
            reinterpret_cast<void (__cdecl *)()>(entry)();
            value = 0;
        } else {
            value = reinterpret_cast<uint32_t (__cdecl *)()>(entry)();
        }
        std::memcpy(packet, object - 4, 16);
        if (slot || init || cleanup || startup) p->object[0] -= delta;
        const auto origin = reinterpret_cast<uint32_t>(packet);
        const auto end = reinterpret_cast<uint32_t>(list[0]) - origin;
        const auto begin = reinterpret_cast<uint32_t>(list[1]) - origin;
        if ((startup || registration) && end > p->end && end <= sizeof(Packet) && !(end & 3)) {
            *reinterpret_cast<uint32_t*>(packet + end - 4) -= delta;
        }
        p->end = end;
        p->begin = begin;
    } __finally {
        std::memcpy(object - 4, savedObject, 16);
        std::memcpy(list, savedList, 8);
        growSlot = savedGrow;
        sizeSlot = savedSize;
        active = nullptr;
        DWORD ignored;
        restored = VirtualProtect(&growSlot, 24, protection, &ignored);
    }
    return restored ? Status::success : Status::importProtectionRestoreFailed;
}

} // namespace exitList
