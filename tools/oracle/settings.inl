constexpr uint32_t settingsStringCount = 28;
constexpr uint32_t settingsEventCount = 30;
constexpr uint32_t settingsTraceOffset = 48;
constexpr uint32_t settingsStateOffset = 528;
constexpr uint32_t settingsEffectBlockBytes = 0x14a4;
constexpr uint32_t settingsControlBlockBytes = 64;
constexpr uint32_t settingsGuardBytes = 4;
constexpr uint32_t settingsStringCapacity = 128;

struct SettingsCalls {
    uintptr_t imageBase;
    BYTE* block;
    uint32_t blockSize;
    void* object;
    uint32_t token;
    uint32_t registerResult;
    const BYTE* lengths;
    BYTE* trace;
    uint32_t count;
    uint32_t stringCount;
    bool invalid;
};

SRWLOCK settingsLock = SRWLOCK_INIT;
SettingsCalls* activeSettingsCalls = nullptr;

void settingsEvent(SettingsCalls& calls, uint32_t kind, uint32_t first, uint32_t second,
    uint32_t third)
{
    const uint32_t row = calls.count++;
    if (row >= settingsEventCount) {
        calls.invalid = true;
        return;
    }
    const uint32_t event[] = {kind, first, second, third};
    std::memcpy(calls.trace + row * sizeof(event), event, sizeof(event));
}

void* __cdecl settingsCreate()
{
    if (!activeSettingsCalls) {
        return nullptr;
    }
    auto& calls = *activeSettingsCalls;
    settingsEvent(calls, 1, 0, 0, 0);
    return calls.token ? calls.object : nullptr;
}

uint32_t __stdcall settingsRegister(void* self, uint32_t code, void* block)
{
    if (!activeSettingsCalls) {
        return 0;
    }
    auto& calls = *activeSettingsCalls;
    const bool validSelf = self == calls.object;
    const auto blockRva = static_cast<uint32_t>(reinterpret_cast<uintptr_t>(block) - calls.imageBase);
    settingsEvent(calls, 3, validSelf ? calls.token : 0, code, blockRva);
    if (!validSelf || block != calls.block) {
        calls.invalid = true;
    }
    return calls.registerResult;
}

int WINAPI settingsLoadString(HINSTANCE module, UINT id, LPSTR buffer, int capacity)
{
    if (!activeSettingsCalls) {
        return 0;
    }
    auto& calls = *activeSettingsCalls;
    const uint32_t index = calls.stringCount++;
    const auto offset = reinterpret_cast<uintptr_t>(buffer) - reinterpret_cast<uintptr_t>(calls.block);
    settingsEvent(calls, 2, reinterpret_cast<uint32_t>(module), id, static_cast<uint32_t>(offset));
    if (index >= settingsStringCount || capacity != static_cast<int>(settingsStringCapacity)
        || calls.blockSize < settingsStringCapacity || offset > calls.blockSize - settingsStringCapacity) {
        calls.invalid = true;
        return 0;
    }

    const uint32_t length = calls.lengths[index];
    if (length == 255) {
        return 0;
    }
    auto* bytes = reinterpret_cast<BYTE*>(buffer);
    for (uint32_t i = 0; i < length; ++i) {
        bytes[i] = static_cast<BYTE>(1 + (id % 255 + i) % 255);
    }
    bytes[length] = 0;
    return static_cast<int>(length);
}

Status settings(bool effect, void* entry, BYTE* memory, uint32_t memoryCapacity, BYTE* packet,
    uint32_t packetLength, uint16_t& control, uint32_t& result)
{
    constexpr uint32_t instanceRva = 0x26c4c;
    const uint32_t stateRva = effect ? 0x255d4 : 0x42474;
    const uint32_t blockSize = effect ? settingsEffectBlockBytes : settingsControlBlockBytes;
    const uint32_t stateSize = blockSize + 2 * settingsGuardBytes;
    const uint32_t requiredMemory = effect ? instanceRva - stateRva + sizeof(uint32_t) : stateSize;
    const auto memoryAddress = reinterpret_cast<uintptr_t>(memory);
    if (memoryAddress <= stateRva || memoryCapacity < requiredMemory) {
        return Status::invalidMemory;
    }
    if (!packet || packetLength != settingsStateOffset + stateSize) {
        return Status::invalidPacket;
    }

    const auto imageBase = memoryAddress - stateRva;
    const auto rva = reinterpret_cast<uintptr_t>(entry) - imageBase;
    const bool initialize = rva == (effect ? 0x14090u : 0x32260u);
    const bool thunk = rva == (effect ? 0x14816u : 0x32d74u);
    const bool fillsStrings = effect && rva == 0xe9c0;
    const bool loadsString = effect && (rva == 0xecc0 || rva == 0xecf0);
    if (!entry || (!initialize && !thunk && !fillsStrings && !loadsString)) {
        return Status::invalidEntry;
    }

    uint32_t input[4];
    std::memcpy(input, packet, sizeof(input));
    if ((loadsString && input[1] > 0x3ff) || (initialize && input[2] == 0)) {
        return Status::invalidPacket;
    }
    const BYTE* lengths = packet + sizeof(input);
    for (uint32_t i = 0; i < settingsStringCount; ++i) {
        if (lengths[i] >= settingsStringCapacity && lengths[i] != 255) {
            return Status::invalidPacket;
        }
    }

    using Create = decltype(&settingsCreate);
    using LoadStringImport = decltype(&settingsLoadString);
    using Register = decltype(&settingsRegister);
    using Initialize = uint32_t (__cdecl *)();
    using FillStrings = uint32_t (__thiscall *)(void*);
    using LoadOneString = uint32_t (__thiscall *)(void*, uint32_t);
    Register table[10] = {};
    table[0x24 / sizeof(Register)] = settingsRegister;
    Register* object = table;
    SettingsCalls calls = {
        imageBase, memory + settingsGuardBytes, blockSize, &object, input[2], input[3], lengths,
        packet + settingsTraceOffset, 0, 0, false
    };

    auto* createSlot = reinterpret_cast<Create*>(imageBase + (effect ? 0x1e0e4 : 0x3b0c8));
    auto* loadSlot = effect ? reinterpret_cast<LoadStringImport*>(imageBase + 0x1e0dc) : nullptr;
    auto* instance = effect ? reinterpret_cast<BYTE*>(imageBase + instanceRva) : nullptr;
    AcquireSRWLockExclusive(&settingsLock);

    // Both Effect imports share the page containing its CreateGameSettings slot.
    DWORD originalProtection;
    if (!VirtualProtect(createSlot, sizeof(*createSlot), PAGE_READWRITE, &originalProtection)) {
        ReleaseSRWLockExclusive(&settingsLock);
        return Status::importProtectionChangeFailed;
    }

    Create originalCreate = nullptr;
    LoadStringImport originalLoad = nullptr;
    uint32_t originalInstance = 0;
    BYTE originalState[settingsEffectBlockBytes + 2 * settingsGuardBytes];
    bool restoreState = false;
    BOOL restored;
    __try {
        originalCreate = *createSlot;
        std::memcpy(originalState, memory, stateSize);
        if (effect) {
            originalLoad = *loadSlot;
            std::memcpy(&originalInstance, instance, sizeof(originalInstance));
        }
        restoreState = true;

        std::memcpy(memory, packet + settingsStateOffset, stateSize);
        if (effect) {
            std::memcpy(instance, &input[0], sizeof(input[0]));
            *loadSlot = settingsLoadString;
        }
        activeSettingsCalls = &calls;
        *createSlot = settingsCreate;

        if (initialize) {
            result = reinterpret_cast<Initialize>(entry)();
            control = readControlWord();
        } else if (thunk) {
            void* returned = reinterpret_cast<Create>(entry)();
            control = readControlWord();
            calls.invalid = calls.invalid || returned != (calls.token ? calls.object : nullptr);
            result = returned == calls.object ? calls.token : 0;
        } else if (fillsStrings) {
            result = reinterpret_cast<FillStrings>(entry)(calls.block);
            control = readControlWord();
        } else {
            result = reinterpret_cast<LoadOneString>(entry)(calls.block, input[1]);
            control = readControlWord();
        }

        if (effect) {
            std::memcpy(packet, instance, sizeof(originalInstance));
        }
        std::memcpy(packet + 44, &calls.count, sizeof(calls.count));
        std::memcpy(packet + settingsStateOffset, memory, stateSize);
    } __finally {
        if (restoreState) {
            *createSlot = originalCreate;
            if (effect) {
                *loadSlot = originalLoad;
                std::memcpy(instance, &originalInstance, sizeof(originalInstance));
            }
            activeSettingsCalls = nullptr;
            std::memcpy(memory, originalState, stateSize);
        }
        DWORD discardedProtection;
        restored = VirtualProtect(createSlot, sizeof(*createSlot), originalProtection, &discardedProtection);
        ReleaseSRWLockExclusive(&settingsLock);
    }
    if (!restored) {
        return Status::importProtectionRestoreFailed;
    }
    const uint32_t expectedStrings = effect && (initialize || fillsStrings)
        ? settingsStringCount : (loadsString ? 1 : 0);
    const uint32_t expectedCalls = expectedStrings + (initialize ? 2 : (thunk ? 1 : 0));
    return calls.invalid || calls.count != expectedCalls || calls.stringCount != expectedStrings
        ? Status::invalidSettingsCall : Status::success;
}
