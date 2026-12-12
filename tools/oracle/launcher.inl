constexpr uint32_t launcherStateBytes = 44;

struct LauncherCalls {
    uint32_t replies[9];
    BYTE* trace;
    uint32_t count;
    bool invalid;
};

SRWLOCK launcherLock = SRWLOCK_INIT;
LauncherCalls* activeLauncherCalls = nullptr;

uint32_t launcherReply(bool loading, uint32_t module, const char* name)
{
    if (!activeLauncherCalls) {
        return 0;
    }
    auto& calls = *activeLauncherCalls;
    const uint32_t index = calls.count++;
    constexpr uintptr_t namesBegin = 0x406050;
    constexpr uintptr_t namesEnd = 0x4060ca;
    const uintptr_t address = reinterpret_cast<uintptr_t>(name);
    if (index >= _countof(calls.replies) || address < namesBegin || address > namesEnd) {
        calls.invalid = true;
        return 0;
    }

    const size_t available = namesEnd - address + 1;
    constexpr size_t nameCapacity = 20;
    const auto* nul = static_cast<const char*>(std::memchr(name, 0,
        available < nameCapacity ? available : nameCapacity));
    if (!nul) {
        calls.invalid = true;
        return 0;
    }

    BYTE* row = calls.trace + (sizeof(module) + nameCapacity) * index;
    std::memcpy(row, &module, sizeof(module));
    std::memcpy(row + sizeof(module), name, nul - name + 1);
    if (loading != (index == 0) || (!loading && (module == 0 || module != calls.replies[0]))) {
        calls.invalid = true;
    }
    return calls.invalid ? 0 : calls.replies[index];
}

HMODULE WINAPI launcherLoadLibrary(const char* name)
{
    return reinterpret_cast<HMODULE>(launcherReply(true, 0, name));
}

FARPROC WINAPI launcherGetProcAddress(HMODULE module, const char* name)
{
    return reinterpret_cast<FARPROC>(launcherReply(false, reinterpret_cast<uint32_t>(module), name));
}

Status launcher(void* entry, BYTE* memory, BYTE* packet, uint16_t& control, uint32_t& result)
{
    if (entry != reinterpret_cast<void*>(0x401080) || memory != reinterpret_cast<BYTE*>(0x4066a8)) {
        return Status::invalidEntry;
    }

    using Entry = uint32_t (__cdecl *)();
    const auto importPage = reinterpret_cast<void*>(0x405000);
    const auto loadSlot = reinterpret_cast<decltype(&launcherLoadLibrary)*>(0x405004);
    const auto lookupSlot = reinterpret_cast<decltype(&launcherGetProcAddress)*>(0x40505c);
    AcquireSRWLockExclusive(&launcherLock);

    // DONT_RESOLVE_DLL_REFERENCES leaves both slots unresolved in the test image.
    DWORD originalProtection;
    if (!VirtualProtect(importPage, 0x1000, PAGE_READWRITE, &originalProtection)) {
        ReleaseSRWLockExclusive(&launcherLock);
        return Status::importProtectionChangeFailed;
    }
    const auto originalLoad = *loadSlot;
    const auto originalLookup = *lookupSlot;
    BYTE initial[launcherStateBytes];
    std::memcpy(initial, memory, sizeof(initial));
    LauncherCalls calls = {{}, packet + 84, 0, false};
    std::memcpy(calls.replies, packet + launcherStateBytes, sizeof(calls.replies));

    BOOL restored;
    __try {
        std::memcpy(memory, packet, sizeof(initial));
        activeLauncherCalls = &calls;
        *loadSlot = launcherLoadLibrary;
        *lookupSlot = launcherGetProcAddress;

        result = reinterpret_cast<Entry>(entry)();
        control = readControlWord();
        std::memcpy(packet, memory, sizeof(initial));
        std::memcpy(packet + 80, &calls.count, sizeof(calls.count));
    } __finally {
        *loadSlot = originalLoad;
        *lookupSlot = originalLookup;
        activeLauncherCalls = nullptr;
        std::memcpy(memory, initial, sizeof(initial));
        DWORD discardedProtection;
        restored = VirtualProtect(importPage, 0x1000, originalProtection, &discardedProtection);
        ReleaseSRWLockExclusive(&launcherLock);
    }
    if (!restored) {
        return Status::importProtectionRestoreFailed;
    }
    const uint32_t expectedCalls = calls.replies[0] ? _countof(calls.replies) : 1;
    return calls.invalid || calls.count != expectedCalls ? Status::invalidLauncherCall : Status::success;
}
