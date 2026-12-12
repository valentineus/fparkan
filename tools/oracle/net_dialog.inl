constexpr uint32_t netDialogHostRva = 0x10044;
constexpr uint32_t netDialogInstanceRva = 0x14fc8;
constexpr uint32_t netDialogFlagRva = 0x18728;
constexpr uint32_t netDialogEntryRva = 0x1e70;
constexpr uint32_t netDialogCallbackRva = 0x1eb0;
constexpr uint32_t netDialogMaxMessages = 4;
constexpr uint32_t netDialogMaxEvents = 5;
constexpr uint32_t netDialogEventCountOffset = 80;
constexpr uint32_t netDialogTraceOffset = 84;
constexpr uint32_t netDialogRepliesOffset = 244;
constexpr uint32_t netDialogPacketBytes = 260;

struct NetDialogMessage {
    UINT message;
    WPARAM wparam;
    LPARAM lparam;
};

struct NetDialogInput {
    uint32_t globals[3];
    uint32_t window;
    uint32_t parent;
    uint32_t messageCount;
    uint32_t dialogReply;
    uint32_t windowReply;
    NetDialogMessage messages[netDialogMaxMessages];
};
static_assert(sizeof(NetDialogInput) == netDialogEventCountOffset, "Unexpected dialog packet layout");

struct NetDialogCalls {
    uintptr_t imageBase;
    const BYTE* host;
    const BYTE* flag;
    const NetDialogInput* input;
    BYTE* packet;
    uint32_t eventCount;
    bool invalid;
};

SRWLOCK netDialogLock = SRWLOCK_INIT;
NetDialogCalls* activeNetDialogCalls = nullptr;

void netDialogEvent(NetDialogCalls& calls, uint32_t kind, uint32_t first, uint32_t second,
    uint32_t third = 0, uint32_t fourth = 0, uint32_t fifth = 0)
{
    const uint32_t index = calls.eventCount++;
    if (index >= netDialogMaxEvents) {
        calls.invalid = true;
        return;
    }
    uint32_t event[] = {kind, first, second, third, fourth, fifth, 0, 0};
    std::memcpy(&event[6], calls.host, sizeof(event[6]));
    std::memcpy(&event[7], calls.flag, sizeof(event[7]));
    std::memcpy(calls.packet + netDialogTraceOffset + index * sizeof(event), event, sizeof(event));
}

uint32_t netDialogSend(const NetDialogInput& input, DLGPROC callback, uint32_t index)
{
    const auto& message = input.messages[index];
    return static_cast<uint32_t>(callback(reinterpret_cast<HWND>(input.window), message.message,
        message.wparam, message.lparam));
}

BOOL WINAPI netDialogEnd(HWND window, INT_PTR value)
{
    if (!activeNetDialogCalls) {
        return FALSE;
    }
    auto& calls = *activeNetDialogCalls;
    netDialogEvent(calls, 2, reinterpret_cast<uint32_t>(window), static_cast<uint32_t>(value));
    return static_cast<BOOL>(calls.input->windowReply);
}

HWND WINAPI netDialogFocus(HWND window)
{
    if (!activeNetDialogCalls) {
        return nullptr;
    }
    auto& calls = *activeNetDialogCalls;
    netDialogEvent(calls, 3, reinterpret_cast<uint32_t>(window), 0);
    return reinterpret_cast<HWND>(calls.input->windowReply);
}

INT_PTR WINAPI netDialogBox(HINSTANCE instance, LPCSTR templateName, HWND parent, DLGPROC callback,
    LPARAM initParam)
{
    if (!activeNetDialogCalls) {
        return 0;
    }
    auto& calls = *activeNetDialogCalls;
    const auto callbackRva = static_cast<uint32_t>(reinterpret_cast<uintptr_t>(callback) - calls.imageBase);
    netDialogEvent(calls, 1, reinterpret_cast<uint32_t>(instance), reinterpret_cast<uint32_t>(templateName),
        reinterpret_cast<uint32_t>(parent), callbackRva, static_cast<uint32_t>(initParam));
    if (callbackRva != netDialogCallbackRva) {
        calls.invalid = true;
        return 0;
    }

    for (uint32_t i = 0; i < calls.input->messageCount; ++i) {
        const uint32_t reply = netDialogSend(*calls.input, callback, i);
        std::memcpy(calls.packet + netDialogRepliesOffset + i * sizeof(reply), &reply, sizeof(reply));
    }
    return static_cast<INT_PTR>(calls.input->dialogReply);
}

Status netDialog(void* entry, BYTE* memory, uint32_t memoryCapacity, BYTE* packet,
    uint32_t packetLength, uint16_t& control, uint32_t& result)
{
    const auto memoryAddress = reinterpret_cast<uintptr_t>(memory);
    if (memoryAddress <= netDialogHostRva
        || memoryCapacity < netDialogFlagRva - netDialogHostRva + sizeof(uint32_t)) {
        return Status::invalidMemory;
    }
    if (!packet || packetLength != netDialogPacketBytes) {
        return Status::invalidPacket;
    }

    const auto imageBase = memoryAddress - netDialogHostRva;
    const auto rva = reinterpret_cast<uintptr_t>(entry) - imageBase;
    const bool direct = rva == netDialogCallbackRva;
    if (!entry || (!direct && rva != netDialogEntryRva)) {
        return Status::invalidEntry;
    }

    NetDialogInput input;
    std::memcpy(&input, packet, sizeof(input));
    if (input.messageCount > netDialogMaxMessages || (direct && input.messageCount != 1)) {
        return Status::invalidPacket;
    }

    BYTE* globals[] = {
        reinterpret_cast<BYTE*>(imageBase + netDialogInstanceRva),
        memory,
        reinterpret_cast<BYTE*>(imageBase + netDialogFlagRva),
    };
    NetDialogCalls calls = {imageBase, globals[1], globals[2], &input, packet, 0, false};

    using EndImport = decltype(&netDialogEnd);
    using FocusImport = decltype(&netDialogFocus);
    using BoxImport = decltype(&netDialogBox);
    using Entry = uint32_t (WINAPI *)(HWND);
    auto* endSlot = reinterpret_cast<EndImport*>(imageBase + 0xe0ec);
    auto* focusSlot = reinterpret_cast<FocusImport*>(imageBase + 0xe0f0);
    auto* boxSlot = reinterpret_cast<BoxImport*>(imageBase + 0xe0f4);
    AcquireSRWLockExclusive(&netDialogLock);

    // All three unresolved imports occupy the same page.
    DWORD originalProtection;
    if (!VirtualProtect(endSlot, sizeof(*endSlot), PAGE_READWRITE, &originalProtection)) {
        ReleaseSRWLockExclusive(&netDialogLock);
        return Status::importProtectionChangeFailed;
    }

    EndImport originalEnd = nullptr;
    FocusImport originalFocus = nullptr;
    BoxImport originalBox = nullptr;
    uint32_t originalGlobals[_countof(globals)];
    bool restoreState = false;
    BOOL restored;
    __try {
        originalEnd = *endSlot;
        originalFocus = *focusSlot;
        originalBox = *boxSlot;
        for (uint32_t i = 0; i < _countof(globals); ++i) {
            std::memcpy(&originalGlobals[i], globals[i], sizeof(originalGlobals[i]));
        }
        restoreState = true;

        for (uint32_t i = 0; i < _countof(globals); ++i) {
            std::memcpy(globals[i], &input.globals[i], sizeof(input.globals[i]));
        }
        activeNetDialogCalls = &calls;
        *endSlot = netDialogEnd;
        *focusSlot = netDialogFocus;
        *boxSlot = netDialogBox;

        if (direct) {
            result = netDialogSend(input, reinterpret_cast<DLGPROC>(entry), 0);
            control = readControlWord();
            std::memcpy(packet + netDialogRepliesOffset, &result, sizeof(result));
        } else {
            result = reinterpret_cast<Entry>(entry)(reinterpret_cast<HWND>(input.parent));
            control = readControlWord();
        }

        for (uint32_t i = 0; i < _countof(globals); ++i) {
            std::memcpy(packet + i * sizeof(uint32_t), globals[i], sizeof(uint32_t));
        }
        std::memcpy(packet + netDialogEventCountOffset, &calls.eventCount, sizeof(calls.eventCount));
    } __finally {
        if (restoreState) {
            *endSlot = originalEnd;
            *focusSlot = originalFocus;
            *boxSlot = originalBox;
            activeNetDialogCalls = nullptr;
            for (uint32_t i = 0; i < _countof(globals); ++i) {
                std::memcpy(globals[i], &originalGlobals[i], sizeof(originalGlobals[i]));
            }
        }
        DWORD discardedProtection;
        restored = VirtualProtect(endSlot, sizeof(*endSlot), originalProtection, &discardedProtection);
        ReleaseSRWLockExclusive(&netDialogLock);
    }
    if (!restored) {
        return Status::importProtectionRestoreFailed;
    }
    return calls.invalid ? Status::invalidNetDialogCall : Status::success;
}
