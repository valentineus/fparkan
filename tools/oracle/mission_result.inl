namespace missionResult {
constexpr uintptr_t entryRva = 0x611d0;
constexpr uintptr_t importRva = 0xe42cc;
constexpr uintptr_t poolRva = 0x109030;
constexpr uintptr_t gameRva = 0x10a5f8;
constexpr auto statusOffset = 8;
constexpr auto flagOffset = 0x157;
constexpr auto blockBytes = 24;

struct Fixture {
    alignas(void*) BYTE game[0x200];
    alignas(void*) BYTE app[0x200];
    alignas(void*) BYTE manager[0x40];
};

struct Sound;
using SoundCall = void (__fastcall *)(Sound*, void*, const void*, uint32_t);
struct Sound {
    const SoundCall* table;
};

struct Context {
    Fixture fixture;
    BYTE* packet;
    Sound sound;
    alignas(void*) BYTE blocks[2][blockBytes];
    uint32_t soundCount;
    bool soundValid;
};

Context* active = nullptr;

Sound* __cdecl getSound()
{
    return &active->sound;
}

void __fastcall captureSound(Sound* self, void*, const void* string, uint32_t arg)
{
    auto& context = *active;
    uint32_t status;
    std::memcpy(&status, context.fixture.game + statusOffset, sizeof(status));
    const uint32_t observation[] = {++context.soundCount, status,
        context.fixture.app[flagOffset], arg};
    std::memcpy(context.packet + 24, observation, sizeof(observation));

    if (self != &context.sound || !string) {
        context.soundValid = false;
        return;
    }
    struct {
        const BYTE* begin;
        const BYTE* end;
        const BYTE* capacity;
    } name;
    std::memcpy(&name, string, sizeof(name));
    const auto begin = reinterpret_cast<uintptr_t>(name.begin);
    const auto end = reinterpret_cast<uintptr_t>(name.end);
    const auto capacity = reinterpret_cast<uintptr_t>(name.capacity);
    if ((name.begin != context.blocks[0] && name.begin != context.blocks[1])
        || end < begin || end - begin >= blockBytes
        || capacity < end || capacity - begin > blockBytes || *name.end != 0) {
        context.soundValid = false;
        return;
    }
    std::memcpy(context.packet + 40, name.begin, end - begin + 1);
}

// iron3d.dll (GOG), FUN_100611d0 at RVA 0x611d0.
Status invoke(void* entry, BYTE* memory, BYTE* packet, uint16_t& control, uint32_t& value)
{
    static_assert(sizeof(void*) == 4 && sizeof(SoundCall) == 4);
    const auto base = reinterpret_cast<uintptr_t>(memory) - importRva;
    if (reinterpret_cast<uintptr_t>(entry) != base + entryRva) return Status::invalidEntry;

    struct {
        uint32_t mode, command, payload, gate, status, flag, soundCount;
    } input;
    std::memcpy(&input, packet, sizeof(input));
    if (input.gate > 1 || input.flag > 255 || input.soundCount != 0
        || (input.gate == 0 && (input.mode > 1 || input.command != 0))) {
        return Status::invalidPacket;
    }

    Context context{};
    context.packet = packet;
    context.soundValid = true;
    const SoundCall soundTable[5] = {nullptr, nullptr, nullptr, nullptr, captureSound};
    context.sound.table = soundTable;
    auto& fixture = context.fixture;
    auto* const game = fixture.game;
    auto* const app = fixture.app;
    auto* const manager = fixture.manager;
    std::memcpy(game + 4, &app, sizeof(app));
    std::memcpy(game + statusOffset, &input.status, sizeof(input.status));
    std::memcpy(game + 0x2c, &manager, sizeof(manager));
    game[0xe5] = static_cast<BYTE>(input.gate);
    app[flagOffset] = static_cast<BYTE>(input.flag);
    Fixture before = fixture;

    auto& gameSlot = *reinterpret_cast<BYTE**>(base + gameRva);
    auto& poolSlot = *reinterpret_cast<BYTE**>(base + poolRva);
    using GetSound = decltype(&getSound);
    static_assert(sizeof(GetSound) == 4);
    auto& importSlot = *reinterpret_cast<GetSound*>(memory);
    DWORD protection;
    if (!VirtualProtect(memory, sizeof(importSlot), PAGE_READWRITE, &protection)) {
        return Status::importProtectionChangeFailed;
    }
    const auto savedImport = importSlot;
    const auto savedGame = gameSlot;
    const auto savedPool = poolSlot;
    auto* const first = context.blocks[0];
    auto* const second = context.blocks[1];
    std::memcpy(first, &second, sizeof(second));
    gameSlot = game;
    poolSlot = first;
    active = &context;
    importSlot = getSound;

    using Entry = uint32_t (__cdecl *)(uint32_t, uint32_t, uint32_t);
    value = reinterpret_cast<Entry>(entry)(input.mode, input.command, input.payload);
    control = readControlWord();

    BYTE* firstLink;
    BYTE* secondLink;
    std::memcpy(&firstLink, first, sizeof(firstLink));
    std::memcpy(&secondLink, second, sizeof(secondLink));
    const bool poolReturned = (poolSlot == first && firstLink == second && !secondLink)
        || (poolSlot == second && secondLink == first && !firstLink);
    const bool gameSlotUnchanged = gameSlot == game;
    importSlot = savedImport;
    active = nullptr;
    poolSlot = savedPool;
    gameSlot = savedGame;
    DWORD ignored;
    if (!VirtualProtect(memory, sizeof(importSlot), protection, &ignored)) {
        return Status::importProtectionRestoreFailed;
    }

    const uint32_t flag = app[flagOffset];
    std::memcpy(packet + 16, game + statusOffset, sizeof(uint32_t));
    std::memcpy(packet + 20, &flag, sizeof(flag));
    std::memcpy(before.game + statusOffset, game + statusOffset, sizeof(uint32_t));
    before.app[flagOffset] = app[flagOffset];
    if (!poolReturned || !gameSlotUnchanged || !context.soundValid
        || std::memcmp(&before, &fixture, sizeof(fixture)) != 0) {
        return Status::invalidMemory;
    }
    return Status::success;
}
} // namespace missionResult
