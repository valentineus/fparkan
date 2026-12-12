namespace hemisphere {

// Terrain's CRT rounds even zero-byte requests up to a 16-byte block.
// Preserve the input fill in every allocation, including its trailing bytes.
thread_local BYTE* cursor;
thread_local BYTE* limit;

LPVOID WINAPI allocate(HANDLE, DWORD flags, SIZE_T size)
{
    if (flags || !size || size > static_cast<size_t>(limit - cursor)) {
        RaiseException(ERROR_INVALID_DATA, EXCEPTION_NONCONTINUABLE, 0, nullptr);
    }
    BYTE* block = cursor;
    cursor += size;
    return block;
}

void normalizeTables(BYTE* packet)
{
    const auto base = reinterpret_cast<uint32_t>(packet);
    for (unsigned field = 0x16f4; field <= 0x171c; field += 8) {
        *reinterpret_cast<uint32_t*>(packet + field) -= base;
    }
    // Six columns of twelve pointers. Each points to (address, stride) pairs.
    for (unsigned column = 0; column < 6; ++column) {
        for (unsigned i = 0; i < 12; ++i) {
            const auto count = *reinterpret_cast<uint32_t*>(
                packet + (column < 3 ? 0x1730 : 0x1760) + 4 * i);
            auto& table = *reinterpret_cast<uint32_t*>(packet + 0x1790 + 0x30 * column + 4 * i);
            table -= base;
            for (unsigned j = 0; j < count; ++j) {
                *reinterpret_cast<uint32_t*>(packet + table + 8 * j) -= base;
            }
        }
    }
}

uint32_t generate(uint32_t abi, void* entry, BYTE* packet)
{
    if (abi == op9InitAbi) {
        using Init = uint32_t (__thiscall *)(BYTE*);
        uint32_t result = reinterpret_cast<Init>(entry)(packet);
        normalizeTables(packet);
        return result;
    }
    using Cap = uint32_t (__fastcall *)(int, int, int, BYTE*, BYTE*, BYTE*);
    using Quad = uint32_t (__fastcall *)(int, int, int, int, BYTE*, BYTE*, BYTE*);
    const auto* args = reinterpret_cast<int*>(packet);
    const uint32_t result = abi == op9CapAbi
        ? reinterpret_cast<Cap>(entry)(args[0], args[1], args[2], packet + 16, packet + 24, packet + 32)
        : reinterpret_cast<Quad>(entry)(args[0], args[1], args[2], args[3], packet + 16, packet + 24, packet + 32);
    const auto base = reinterpret_cast<uint32_t>(packet);
    for (unsigned field = 16; field <= 32; field += 8) {
        *reinterpret_cast<uint32_t*>(packet + field) -= base;
    }
    return result - base;
}

Status invoke(uint32_t abi, void* entry, BYTE* memory, BYTE* packet, uint32_t length, uint32_t& value)
{
    BYTE* base = memory - 0x64090;
    const unsigned rva = abi == op9CapAbi ? 0x18190 : abi == op9QuadAbi ? 0x18310 : 0x18520;
    if (entry != base + rva) return Status::invalidEntry;
    // DONT_RESOLVE_DLL_REFERENCES leaves the private CRT's small heap disabled.
    if (*reinterpret_cast<uint32_t*>(base + 0x75184) != 0) return Status::invalidMemory;
    auto& slot = *reinterpret_cast<decltype(&allocate)*>(memory);
    const auto saved = slot;
    DWORD protection;
    if (!VirtualProtect(memory, sizeof(slot), PAGE_READWRITE, &protection)) {
        return Status::importProtectionChangeFailed;
    }
    BOOL restored;
    __try {
        cursor = packet + (abi == op9InitAbi ? 0x18b0 : 48);
        limit = packet + length;
        slot = allocate;
        value = generate(abi, entry, packet);
    } __finally {
        slot = saved;
        DWORD discarded;
        restored = VirtualProtect(memory, sizeof(slot), protection, &discarded);
    }
    if (!restored) return Status::importProtectionRestoreFailed;
    return cursor == limit ? Status::success : Status::invalidPacket;
}

} // namespace hemisphere
