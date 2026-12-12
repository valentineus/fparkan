// GOG iron3d.dll. The game pointer at RVA 0x10a5f8 is restored after each call.
namespace satellite {

struct Relation {
    uintptr_t* table;
    uint32_t* words;
};

uint32_t __stdcall query(Relation* self, uint32_t observer)
{
    uint32_t* words = self->words;
    const uint32_t i = words[6]++;
    if (i >= 3) {
        return UINT32_MAX;
    }
    words[7 + i] = observer;
    return words[3 + i];
}

struct Fixture {
    uint32_t game[8];
    uint32_t mission[(0x724 + 8 * 0x68) / 4];
    uint32_t landscape[3];
    uint32_t map[0x264 / 4];
    uintptr_t table[9];
    Relation relation;
};

Status color(void* entry, uint32_t rva, uint32_t* words, Fixture& fixture, uint32_t& value)
{
    uint32_t* clan = fixture.mission + (0x724 + words[1] * 0x68) / 4;
    using Unary = uint32_t (__thiscall *)(void*);
    using Binary = uint32_t (__thiscall *)(void*, uint32_t);
    using Color = uint32_t (__thiscall *)(void*, uint32_t, uint32_t);
    if (rva == 0x658a0) {
        value = reinterpret_cast<Color>(entry)(fixture.map, words[0], words[1]);
    } else if (rva == 0x39610 || rva == 0x39620) {
        value = reinterpret_cast<Unary>(entry)(clan);
    } else if (rva == 0x395b0 || rva == 0x395d0 || rva == 0x395f0) {
        value = reinterpret_cast<Binary>(entry)(clan, words[0]);
    } else {
        return Status::invalidEntry;
    }
    return words[6] <= 3 ? Status::success : Status::invalidPacket;
}

Status project(void* entry, uint32_t* words, Fixture& fixture, uint32_t& value)
{
    using Project = uint32_t* (__thiscall *)(void*, uint32_t, uint32_t, uint32_t*, uint32_t*);
    uint32_t* result = reinterpret_cast<Project>(entry)(
        fixture.map, words[0], words[1], words + 8, words + 9);
    uint16_t status;
    __asm fnstsw status
    std::memcpy(words + 10, &status, 2);
    if (result != words + 9) {
        return Status::invalidPacket;
    }
    value = 36; // byte offset of the returned Y pointer
    return Status::success;
}

Status invoke(void* entry, BYTE* memory, BYTE* packet, uint32_t length,
    uint16_t& control, uint32_t& value)
{
    const uint32_t rva = reinterpret_cast<uint32_t>(entry) - reinterpret_cast<uint32_t>(memory) + 0x10a5f8;
    if (rva == 0x9f460) {
        if (length != 4) {
            return Status::invalidPacket;
        }
        uint32_t flags;
        std::memcpy(&flags, packet, 4);
        value = reinterpret_cast<uint32_t (__fastcall *)(uint32_t)>(entry)(flags);
        control = readControlWord();
        return Status::success;
    }
    uint32_t words[11] = {};
    if (length != (rva == 0x745f0 ? 42u : 40u)) {
        return Status::invalidPacket;
    }
    std::memcpy(words, packet, length);
    Fixture fixture = {};
    fixture.game[7] = reinterpret_cast<uint32_t>(fixture.mission);
    if (rva == 0x745f0) {
        fixture.mission[0x718 / 4] = reinterpret_cast<uint32_t>(fixture.landscape);
        fixture.landscape[2] = words[2];
        fixture.map[0x260 / 4] = words[3];
        fixture.map[0x1c4 / 4] = words[4];
        fixture.map[0x1d4 / 4] = words[5];
        fixture.map[0x200 / 4] = words[6];
        fixture.map[0x210 / 4] = words[7];
    } else {
        if (words[1] >= 8 || words[6] != 0) {
            return Status::invalidPacket;
        }
        fixture.table[8] = reinterpret_cast<uintptr_t>(&query);
        fixture.relation = {fixture.table, words};
        uint32_t* clan = fixture.mission + (0x724 + words[1] * 0x68) / 4;
        clan[3] = words[2];
        clan[0x50 / 4] = reinterpret_cast<uint32_t>(&fixture.relation);
    }
    const Fixture before = fixture;
    uint32_t saved;
    std::memcpy(&saved, memory, 4);
    const uint32_t game = reinterpret_cast<uint32_t>(fixture.game);
    std::memcpy(memory, &game, 4);
    const Status status = rva == 0x745f0 ? project(entry, words, fixture, value)
        : color(entry, rva, words, fixture, value);
    control = readControlWord();
    const bool changed = std::memcmp(memory, &game, 4) || std::memcmp(&fixture, &before, sizeof(fixture));
    std::memcpy(memory, &saved, 4);
    std::memcpy(packet, words, length);
    return changed ? Status::invalidMemory : status;
}

} // namespace satellite
