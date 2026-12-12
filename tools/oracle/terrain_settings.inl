// GOG Terrain.dll. The descriptor array ends where the settings object begins.
namespace terrainSettings {

constexpr uint32_t tableBytes = 36 * 36;
constexpr uint32_t blockBytes = 0xb8;
constexpr uint32_t blockVA = 0x10072c30;

Status row(void* entry, bool ranged, BYTE* data, uint32_t length, uint32_t& result)
{
    // Four arguments, a zero-terminated key in 20 bytes, one descriptor.
    if (length != 72 || !std::memchr(data + 16, 0, 20)) return Status::invalidPacket;
    auto args = reinterpret_cast<uint32_t*>(data);
    using Flag = void* (__thiscall *)(void*, void*, uint32_t, uint32_t);
    using Range = void* (__thiscall *)(void*, void*, uint32_t, uint32_t, uint32_t, uint32_t);
    void* dest = data + 36;
    void* returned = ranged
        ? reinterpret_cast<Range>(entry)(dest, data + 16, args[0], args[1], args[2], args[3])
        : reinterpret_cast<Flag>(entry)(dest, data + 16, args[0], args[3]);
    if (returned != dest) return Status::invalidSettingsCall;
    result = 36;
    return Status::success;
}

Status descriptors(BYTE* base, uint32_t rva, BYTE* data, uint32_t length, uint32_t& result)
{
    if (length != tableBytes) return Status::invalidPacket;
    BYTE* table = base + 0x72720;
    BYTE saved[tableBytes];
    std::memcpy(saved, table, tableBytes);
    std::memcpy(table, data, tableBytes);
    auto last = reinterpret_cast<BYTE* (__cdecl *)()>(base + rva)();
    std::memcpy(data, table, tableBytes);
    std::memcpy(table, saved, tableBytes);
    if (last != table + 35 * 36) return Status::invalidSettingsCall;
    result = 0x10072c0c;
    return Status::success;
}

// index, value, output, guard, settings object, guard.
struct Method {
    uint32_t index, value, output, before;
    BYTE block[blockBytes];
    uint32_t after;
};

Status method(void* entry, BYTE* base, uint32_t rva, Method& p, uint32_t& result)
{
    using Query = uint32_t (__fastcall *)(void*, uint32_t, uint32_t*);
    using Set = uint32_t (__stdcall *)(void*, uint32_t, uint32_t);
    using Get = uint32_t (__stdcall *)(void*, uint32_t, uint32_t*);
    using Two = uint32_t (__stdcall *)(void*, uint32_t);
    using One = uint32_t (__stdcall *)(void*);
    using This = uint32_t (__thiscall *)(void*);
    void* self = p.block;
    switch (rva) {
    case 0x38970:
        result = reinterpret_cast<Query>(entry)(self, p.index, &p.output);
        if (result) {
            if (p.output != reinterpret_cast<uint32_t>(self)) return Status::invalidSettingsCall;
            p.output = blockVA;
        }
        break;
    case 0x55270: case 0x38700:
        result = reinterpret_cast<This>(entry)(self);
        break;
    case 0x38960:
        result = reinterpret_cast<One>(entry)(self);
        break;
    case 0x38890:
        result = reinterpret_cast<Two>(entry)(self, p.index);
        if (p.index >= 1 && p.index <= 3) {
            if (result != reinterpret_cast<uint32_t>(self)) return Status::invalidSettingsCall;
            result = blockVA;
        }
        break;
    case 0x38620: case 0x38640:
        if (LOWORD(p.index) >= 36) return Status::invalidPacket;
        result = rva == 0x38620 ? reinterpret_cast<Set>(entry)(self, p.index, p.value)
            : reinterpret_cast<Get>(entry)(self, p.index, &p.output);
        break;
    case 0x38670: case 0x38690: case 0x386e0: {
        if (LOWORD(p.index) >= 36) return Status::invalidPacket;
        BYTE* table = base + 0x72720;
        BYTE saved[tableBytes];
        std::memcpy(saved, table, tableBytes);
        reinterpret_cast<void (__cdecl *)()>(base + 0x37f60)();
        result = rva == 0x386e0 ? reinterpret_cast<Two>(entry)(self, p.index)
            : reinterpret_cast<Get>(entry)(self, p.index, &p.output);
        std::memcpy(table, saved, tableBytes);
        break;
    }
    default: return Status::invalidEntry;
    }
    return Status::success;
}

struct Host {
    uint32_t renderer, cap6, cap10, manager, registered, instance, index, length;
    uint32_t count, events[6][4];
    BYTE guarded[blockBytes + 8], text[52];
};

static_assert(sizeof(Host) == 376 && sizeof(Method) == 204);

struct Calls {
    Host* packet;
    BYTE* base;
    void* renderer;
    void* manager;
    bool invalid;
};

// Protected by settingsLock, also used by Control and Effect.
Calls* active;

void event(uint32_t kind, uint32_t x = 0, uint32_t y = 0, uint32_t z = 0)
{
    Host& p = *active->packet;
    if (p.count >= 6) {
        active->invalid = true;
        return;
    }
    uint32_t row[] = {kind, x, y, z};
    std::memcpy(p.events[p.count++], row, sizeof(row));
}

void* __cdecl render()
{
    event(1);
    return active->packet->renderer ? active->renderer : nullptr;
}

uint32_t __fastcall capability(void* self, uint32_t index)
{
    if (self != active->renderer || (index != 6 && index != 10)) active->invalid = true;
    event(2, active->packet->renderer, index);
    return index == 6 ? active->packet->cap6 : active->packet->cap10;
}

uint32_t __fastcall release(void* self)
{
    if (self != active->renderer) active->invalid = true;
    event(3, active->packet->renderer);
    return 0;
}

void __stdcall message(const char* text)
{
    event(4, static_cast<uint32_t>(reinterpret_cast<const BYTE*>(text) - active->base));
}

void* __cdecl create()
{
    event(5);
    return active->packet->manager ? active->manager : nullptr;
}

uint32_t __stdcall attach(void* self, uint32_t code, void* block)
{
    if (self != active->manager || block != active->base + 0x72c30) active->invalid = true;
    event(6, active->packet->manager, code, 0x72c30);
    return active->packet->registered;
}

int WINAPI load(HINSTANCE instance, UINT id, LPSTR dest, int capacity)
{
    event(7, reinterpret_cast<uint32_t>(instance), id, capacity);
    if (reinterpret_cast<BYTE*>(dest) != active->base + 0x726c8 || capacity != 50) {
        active->invalid = true;
        return 0;
    }
    const auto length = active->packet->length;
    if (length == 255) return 0;
    for (uint32_t i = 0; i < length; ++i) dest[i] = static_cast<char>(1 + (id + i) % 255);
    dest[length] = 0;
    return static_cast<int>(length);
}

void runHost(void* entry, uint32_t rva, Calls& calls, uint32_t& result)
{
    Host& p = *calls.packet;
    p.count = 0;
    if (rva == 0x383e0) {
        result = reinterpret_cast<uint32_t (__cdecl *)()>(entry)();
    } else if (rva == 0x54872) {
        reinterpret_cast<decltype(&message)>(entry)(reinterpret_cast<char*>(calls.base + 0x6ccb4));
        result = 0;
    } else if (rva == 0x386b0) {
        using Name = BYTE* (__stdcall *)(void*, uint32_t);
        auto returned = reinterpret_cast<Name>(entry)(calls.base + 0x72c30, p.index);
        if (returned != calls.base + 0x726c8) calls.invalid = true;
        result = 0x100726c8;
    } else {
        const auto returned = reinterpret_cast<decltype(&create)>(entry)();
        result = rva == 0x54848 ? p.renderer : p.manager;
        void* expected = rva == 0x54848 ? calls.renderer : calls.manager;
        if (returned != (result ? expected : nullptr)) calls.invalid = true;
    }
}

Status host(void* entry, BYTE* base, uint32_t rva, Host& p, uint16_t& control, uint32_t& result)
{
    if ((!p.manager && rva == 0x383e0) || (p.length >= 50 && p.length != 255))
        return Status::invalidPacket;
    uint32_t renderer[32] = {}, manager[10] = {};
    renderer[1] = reinterpret_cast<uint32_t>(&release);
    renderer[31] = reinterpret_cast<uint32_t>(&capability);
    manager[9] = reinterpret_cast<uint32_t>(&attach);
    uint32_t* renderTable = renderer;
    uint32_t* managerTable = manager;
    Calls calls = {&p, base, &renderTable, &managerTable, false};
    BYTE* imports = base + 0x64108;
    BYTE savedImports[0x44], savedBlock[sizeof(p.guarded)], savedText[sizeof(p.text)];
    uint32_t savedInstance;
    AcquireSRWLockExclusive(&settingsLock);
    DWORD protection;
    if (!VirtualProtect(imports, sizeof(savedImports), PAGE_READWRITE, &protection)) {
        ReleaseSRWLockExclusive(&settingsLock);
        return Status::importProtectionChangeFailed;
    }
    std::memcpy(savedImports, imports, sizeof(savedImports));
    std::memcpy(savedBlock, base + 0x72c2c, sizeof(savedBlock));
    std::memcpy(savedText, base + 0x726c8, sizeof(savedText));
    std::memcpy(&savedInstance, base + 0x719f0, 4);
    BOOL restored;
    __try {
        std::memcpy(base + 0x72c2c, p.guarded, sizeof(p.guarded));
        std::memcpy(base + 0x726c8, p.text, sizeof(p.text));
        std::memcpy(base + 0x719f0, &p.instance, 4);
        *reinterpret_cast<decltype(&render)*>(base + 0x64108) = render;
        *reinterpret_cast<decltype(&load)*>(base + 0x64128) = load;
        *reinterpret_cast<decltype(&create)*>(base + 0x64134) = create;
        *reinterpret_cast<decltype(&message)*>(base + 0x64148) = message;
        active = &calls;
        runHost(entry, rva, calls, result);
        control = readControlWord();
        std::memcpy(p.guarded, base + 0x72c2c, sizeof(p.guarded));
        std::memcpy(p.text, base + 0x726c8, sizeof(p.text));
        std::memcpy(&p.instance, base + 0x719f0, 4);
    } __finally {
        active = nullptr;
        std::memcpy(imports, savedImports, sizeof(savedImports));
        std::memcpy(base + 0x72c2c, savedBlock, sizeof(savedBlock));
        std::memcpy(base + 0x726c8, savedText, sizeof(savedText));
        std::memcpy(base + 0x719f0, &savedInstance, 4);
        DWORD ignored;
        restored = VirtualProtect(imports, sizeof(savedImports), protection, &ignored);
        ReleaseSRWLockExclusive(&settingsLock);
    }
    if (!restored) return Status::importProtectionRestoreFailed;
    return calls.invalid ? Status::invalidSettingsCall : Status::success;
}

Status invoke(void* entry, BYTE* memory, BYTE* data, uint32_t length, uint16_t& control, uint32_t& result)
{
    BYTE* base = memory - 0x72720;
    const auto rva = reinterpret_cast<uint32_t>(entry) - reinterpret_cast<uint32_t>(base);
    constexpr uint32_t slots[] = {0x38970, 0x55270, 0x38620, 0x38640, 0x38670,
        0x38690, 0x386b0, 0x386e0, 0x38890, 0x38960};
    auto table = reinterpret_cast<void* const*>(base + 0x656f0);
    for (size_t i = 0; i < sizeof(slots) / sizeof(slots[0]); ++i) {
        if (table[i] != base + slots[i]) return Status::invalidSettingsCall;
    }
    Status status;
    if (rva == 0x383e0 || rva == 0x386b0 || rva == 0x54848 || rva == 0x54872 || rva == 0x54890) {
        if (length != sizeof(Host)) return Status::invalidPacket;
        return host(entry, base, rva, *reinterpret_cast<Host*>(data), control, result);
    } else if (rva == 0x37f60) {
        status = descriptors(base, rva, data, length, result);
    } else if (rva == 0x382d0 || rva == 0x38320) {
        status = row(entry, rva == 0x38320, data, length, result);
    } else {
        if (length != sizeof(Method)) return Status::invalidPacket;
        status = method(entry, base, rva, *reinterpret_cast<Method*>(data), result);
    }
    control = readControlWord();
    return status;
}

} // namespace terrainSettings
