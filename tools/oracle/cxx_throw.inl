namespace cxxThrow {

// Stop at Win32. The two DWORDs passed as pointers are opaque test values,
// so never hand them to a C++ exception handler as an object and type info.
constexpr DWORD boundary = 0xe0424358;

void WINAPI capture(DWORD code, DWORD flags, DWORD count, const ULONG_PTR* parameters)
{
    const ULONG_PTR call[] = {code, flags, count, parameters[0], parameters[1], parameters[2]};
    RaiseException(boundary, EXCEPTION_NONCONTINUABLE, _countof(call), call);
}

int filter(EXCEPTION_POINTERS* exception, BYTE* packet)
{
    const auto* record = exception->ExceptionRecord;
    if (record->ExceptionCode != boundary || record->NumberParameters != 6) {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    std::memcpy(packet + 8, record->ExceptionInformation, 24);
    return EXCEPTION_EXECUTE_HANDLER;
}

Status invoke(void* entry, BYTE* memory, BYTE* packet, uint32_t& value)
{
    // FF 15 [RaiseException] follows the argument pushes in both GOG variants.
    const auto* code = static_cast<const BYTE*>(entry);
    const auto* call = code + (code[6] == 0x56 ? 0x33 : 0x2e);
    if (call[0] != 0xff || call[1] != 0x15 || std::memcmp(call + 2, &memory, 4)) {
        return Status::invalidEntry;
    }
    using Throw = void (__stdcall *)(uint32_t, uint32_t);
    uint32_t args[2];
    std::memcpy(args, packet, sizeof(args));
    auto** slot = reinterpret_cast<decltype(&capture)*>(memory);
    DWORD protection;
    if (!VirtualProtect(slot, sizeof(*slot), PAGE_READWRITE, &protection)) {
        return Status::importProtectionChangeFailed;
    }
    const auto saved = *slot;
    BOOL restored;
    value = 0;
    __try {
        *slot = capture;
        __try {
            reinterpret_cast<Throw>(entry)(args[0], args[1]);
        } __except (filter(GetExceptionInformation(), packet)) {
            value = 1;
        }
    } __finally {
        *slot = saved;
        DWORD ignored;
        restored = VirtualProtect(slot, sizeof(*slot), protection, &ignored);
    }
    return restored ? Status::success : Status::importProtectionRestoreFailed;
}

} // namespace cxxThrow
