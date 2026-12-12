// Terrain.dll, GOG. Both vtables are the original DLL tables. Restrict
// the matrix query to a standalone camera, with no scene or parent links.
namespace camera {

constexpr uint32_t tableRva = 0x665b4;
constexpr uint32_t objectTableRva = 0x66558;

Status invoke(void* entry, BYTE* table, BYTE* packet, uint16_t& control, uint32_t& value)
{
    const auto base = reinterpret_cast<uint32_t>(table) - tableRva;
    const auto rva = reinterpret_cast<uint32_t>(entry) - base;
    struct Method { uint32_t rva, slot; };
    constexpr Method methods[] = {
        {0x4f620, 0x20}, {0x4f640, 0x24}, {0x4f650, 0x78}, {0x4f680, 0x7c},
        {0x4f760, 0x50}, {0x4f770, 0x38}, {0x4f980, 0x54}, {0x4f9c0, 0x70},
        {0x4fa20, 0x94}, {0x4fa60, 0x68}, {0x4fae0, 0x8c}, {0x4fb00, 0x90}
    };
    void* method = nullptr;
    for (const auto& m : methods) {
        if (m.rva == rva) std::memcpy(&method, table + m.slot, 4);
    }
    const auto* objectTable = reinterpret_cast<const uint32_t*>(base + objectTableRva);
    if (method != entry || objectTable[8] != base + 0x55110) {
        return Status::invalidEntry;
    }
    auto* camera = reinterpret_cast<uint32_t*>(packet);
    if (camera[0] != tableRva || camera[1] != objectTableRva ||
        camera[3] != 0 || camera[4] != 0xffffffffu) {
        return Status::invalidPacket;
    }
    camera[0] += base;
    camera[1] += base;
    auto* out = camera + 0x1a4 / 4;
    const auto self = reinterpret_cast<uint32_t>(packet);
    using Get = uint32_t (__stdcall *)(void*);
    using Set = uint32_t (__stdcall *)(void*, uint32_t);
    using Copy = uint32_t (__stdcall *)(void*, void*);
    using Position = uint32_t (__stdcall *)(void*, void*, void*);
    using Angles = uint32_t (__stdcall *)(void*, void*, void*, void*);
    using Pair = uint32_t (__stdcall *)(void*, uint32_t, uint32_t);
    using Four = uint32_t (__stdcall *)(void*, uint32_t, uint32_t, uint32_t, uint32_t);
    switch (rva) {
    case 0x4f620: case 0x4f770: case 0x4fae0:
        value = reinterpret_cast<Set>(method)(camera, out[0]) - self;
        break;
    case 0x4f640: case 0x4f760:
        value = reinterpret_cast<Get>(method)(camera);
        break;
    case 0x4f650:
        value = reinterpret_cast<Four>(method)(camera, out[0], out[1], out[2], out[3]) - self;
        break;
    case 0x4f680:
        value = reinterpret_cast<Copy>(method)(camera, out) - self;
        break;
    case 0x4f980:
        value = reinterpret_cast<Position>(method)(camera, out, out + 3);
        break;
    case 0x4f9c0:
        value = reinterpret_cast<Angles>(method)(camera, out, out + 1, out + 2) - self;
        break;
    case 0x4fa20:
        value = reinterpret_cast<Copy>(method)(camera, out);
        out[0] -= self;
        break;
    case 0x4fa60:
        value = reinterpret_cast<Pair>(method)(camera, out[0], out[1]);
        break;
    case 0x4fb00:
        __asm {
            push packet
            call method
            mov edx, packet
            mov ecx, eax
            sub ecx, edx
            mov eax, value
            mov [eax], ecx
            fnstsw word ptr [edx+1b4h]
            fstp tbyte ptr [edx+1a4h]
        }
        break;
    default:
        return Status::invalidEntry;
    }
    if (rva != 0x4fb00) {
        uint16_t sw;
        __asm fnstsw sw
        std::memcpy(packet + 0x1b4, &sw, 2);
    }
    control = readControlWord();
    camera[0] -= base;
    camera[1] -= base;
    return Status::success;
}

} // namespace camera
