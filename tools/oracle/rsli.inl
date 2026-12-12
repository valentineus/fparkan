// GOG Ngi32.dll. The packet contains the arguments, a guarded output and
// an expanded RsLi directory. No handles or payload pointers are followed.
namespace rsli {

constexpr DWORD errorBoundary = 0xe0421940;

// ngiProcessError (0x4340) first formats the numeric error via wsprintfA.
// Stop here, before it shuts down devices, writes a file and exits.
int __cdecl formatError(char*, const char*, uint32_t code)
{
    const ULONG_PTR argument = code;
    RaiseException(errorBoundary, 0, 1, &argument);
    return 0;
}

int capture(EXCEPTION_POINTERS* exception, BYTE* packet)
{
    const auto* record = exception->ExceptionRecord;
    if (record->ExceptionCode != errorBoundary || record->NumberParameters != 1) {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    std::memcpy(packet + 4, record->ExceptionInformation, 4);
    return EXCEPTION_EXECUTE_HANDLER;
}

Status invoke(void* entry, BYTE* memory, BYTE* packet, uint32_t length,
    uint16_t& control, uint32_t& value)
{
    const auto rva = reinterpret_cast<uint32_t>(entry) - reinterpret_cast<uint32_t>(memory) + 0x31154;
    if (rva != 0x19bc0 && rva != 0x19d60 && rva != 0x19db0 && rva != 0x19df0) {
        return Status::invalidEntry;
    }
    auto* library = packet + 64;
    uint32_t count;
    int32_t index;
    std::memcpy(&count, library + 4, 4);
    std::memcpy(&index, packet, 4);
    // Index -1 is observable: the first eight bytes of its name precede
    // the handle. Keep this fixture inside the packet even on that path.
    if (length != 120 + 64ull * count || index < -1 || !std::memchr(packet + 56, 0, 8)) {
        return Status::invalidPacket;
    }
    for (uint32_t i = 0; i < count; ++i) {
        const BYTE* row = library + 0x38 + 64 * i;
        uint32_t mapping;
        std::memcpy(&mapping, row + 0x14, 4);
        if (mapping >= count || !std::memchr(row, 0, 16)) {
            return Status::invalidPacket;
        }
    }

    using Find = uint32_t (__stdcall *)(void*, const BYTE*);
    using Info = BYTE* (__stdcall *)(void*, int32_t, BYTE*);
    using Method = uint32_t (__stdcall *)(void*, int32_t);
    using Count = uint32_t (__stdcall *)(void*);
    DWORD protection;
    if (!VirtualProtect(memory, 4, PAGE_READWRITE, &protection)) {
        return Status::importProtectionChangeFailed;
    }
    auto** slot = reinterpret_cast<decltype(&formatError)*>(memory);
    const auto original = *slot;
    BOOL restored;
    __try {
        *slot = formatError;
        __try {
            if (rva == 0x19bc0) {
                value = reinterpret_cast<Find>(entry)(library, packet + 8);
            } else if (rva == 0x19d60) {
                const auto* next = reinterpret_cast<Info>(entry)(library, index, packet + 32);
                value = reinterpret_cast<uint32_t>(next) - reinterpret_cast<uint32_t>(library);
            } else if (rva == 0x19db0) {
                value = reinterpret_cast<Method>(entry)(library, index);
            } else {
                value = reinterpret_cast<Count>(entry)(library);
            }
        } __except (capture(GetExceptionInformation(), packet)) {
            value = 0;
        }
        control = readControlWord();
    } __finally {
        *slot = original;
        DWORD ignored;
        restored = VirtualProtect(memory, 4, protection, &ignored);
    }
    return restored ? Status::success : Status::importProtectionRestoreFailed;
}

} // namespace rsli
