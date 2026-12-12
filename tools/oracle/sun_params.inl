// GOG Terrain.dll. The interface at object + 4 uses the table at 0x660e0.
namespace sunParams {

struct Packet {
    uint32_t self, index, value, output, before;
    BYTE object[0x9e8];
    uint32_t after;
};
static_assert(sizeof(Packet) == 2560);

Status invoke(void* entry, BYTE* memory, Packet& p, uint32_t& result)
{
    BYTE* base = memory - 0x660e0;
    constexpr uint32_t slots[] = {
        0x4bd20, 0x4bd30, 0x4b6b0, 0x43790, 0xfe20, 0xfe20, 0x41860, 0x45b70,
        0x437a0, 0x437b0, 0x437c0, 0x4b680, 0x4a510, 0x4a550, 0x4b570, 0x4aa40, 0x41850
    };
    auto table = reinterpret_cast<void* const*>(memory);
    for (size_t i = 0; i < _countof(slots); ++i) {
        if (table[i] != base + slots[i]) return Status::invalidSettingsCall;
    }
    using Query = uint32_t (__fastcall *)(uint32_t, uint32_t, uint32_t*);
    using Method = uint32_t (__stdcall *)(void*, uint32_t, uint32_t);
    using Two = uint32_t (__stdcall *)(void*, uint32_t);
    using One = uint32_t (__stdcall *)(void*);
    void* self = p.object + 4;
    result = 0;
    switch (reinterpret_cast<uint32_t>(entry) - reinterpret_cast<uint32_t>(base)) {
    case 0x4b680: case 0x4bd20:
        // These two routines only adjust ECX. No dereference, even at zero.
        result = reinterpret_cast<Query>(entry)(p.self, p.index, &p.output);
        break;
    case 0x4b6b0:
        result = reinterpret_cast<Method>(entry)(self, p.index, p.value);
        if (LOWORD(p.index) == 0 || LOWORD(p.index) == 3) {
            if (result != reinterpret_cast<uint32_t>(self)) return Status::invalidSettingsCall;
            result = p.self;
        }
        break;
    case 0x43790:
        result = reinterpret_cast<uint32_t (__stdcall *)(void*, uint32_t, uint32_t*)>(entry)(self, p.index, &p.output);
        break;
    case 0xfe20:
        reinterpret_cast<void (__stdcall *)(void*, uint32_t, uint32_t*)>(entry)(self, p.index, &p.output);
        break;
    case 0x41860: case 0x45b70: case 0x437c0:
        result = reinterpret_cast<Two>(entry)(self, p.index);
        break;
    case 0x437a0:
        reinterpret_cast<void (__stdcall *)(void*, uint32_t)>(entry)(self, p.index);
        break;
    case 0x437b0:
        result = reinterpret_cast<One>(entry)(self);
        break;
    case 0x41850:
        result = reinterpret_cast<uint32_t (__thiscall *)(void*)>(entry)(p.object);
        break;
    default: return Status::invalidEntry;
    }
    return Status::success;
}

} // namespace sunParams
