// GOG Ngi32.dll g_FastProc + 0x84 and its callers in Terrain, Behavior and iron3d.
namespace pointProjection {

struct Packet {
    uint32_t matrix[12], point[3], before, camera[40], output[3], rva, mxcsr, after;
};
static_assert(sizeof(Packet) == 248);

Status invoke(void* entry, BYTE* memory, BYTE* bytes, uint32_t& result)
{
    // The two SSE routines use MOVAPS. Managed arrays have no such alignment guarantee.
    __declspec(align(16)) Packet p;
    std::memcpy(&p, bytes, sizeof(p));
    if (p.rva != 0x24180 && p.rva != 0x1f850 && p.rva != 0x1d090 && p.rva != 0x1cef0)
        return Status::invalidEntry;
    uint32_t mode = p.mxcsr;
    if (mode != 0x1f80 && mode != 0x9f80) return Status::invalidPacket;
    if (entry == memory - 0x3a058 + p.rva) {
        using Transform = void (__fastcall *)(uint32_t*, uint32_t*);
        __asm ldmxcsr mode
        reinterpret_cast<Transform>(entry)(p.matrix, p.point);
        result = 0;
    } else {
        if (p.camera[0] != 0 || (entry != memory - 0x640f8 + 0x55e80
                && entry != memory - 0x590fc + 0x433d0 && entry != memory - 0xe4180 + 0xcd150))
            return Status::invalidEntry;
        auto ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
        if (!ngi) return Status::invalidMemory;
        auto import = reinterpret_cast<BYTE**>(memory);
        auto slot = reinterpret_cast<BYTE**>(ngi + 0x3a058 + 0x84);
        using Project = uint32_t (__thiscall *)(uint32_t*, uint32_t*, uint32_t*);
        DWORD protection;
        AcquireSRWLockExclusive(&settingsLock);
        if (!VirtualProtect(import, sizeof(*import), PAGE_READWRITE, &protection)) {
            ReleaseSRWLockExclusive(&settingsLock);
            return Status::importProtectionChangeFailed;
        }
        BYTE* oldImport = *import;
        BYTE* oldSlot = *slot;
        uint32_t inPlace[3];
        std::memcpy(inPlace, p.point, sizeof(inPlace));
        uint32_t inPlaceResult = 0;
        BOOL restored;
        __try {
            *import = ngi + 0x3a058;
            *slot = ngi + p.rva;
            p.camera[0] = reinterpret_cast<uint32_t>(p.matrix);
            __asm ldmxcsr mode
            result = reinterpret_cast<Project>(entry)(p.camera, p.point, p.output);
            // The projection wrappers in each DLL pass the same address twice.
            __asm ldmxcsr mode
            inPlaceResult = reinterpret_cast<Project>(entry)(p.camera, inPlace, inPlace);
        } __finally {
            *slot = oldSlot;
            *import = oldImport;
            DWORD ignored;
            restored = VirtualProtect(import, sizeof(*import), protection, &ignored);
            ReleaseSRWLockExclusive(&settingsLock);
        }
        if (!restored) return Status::importProtectionRestoreFailed;
        if (p.camera[0] != reinterpret_cast<uint32_t>(p.matrix)) return Status::invalidMemory;
        if (result != inPlaceResult || std::memcmp(inPlace, result ? p.output : p.point, sizeof(inPlace)))
            return Status::invalidMemory;
        p.camera[0] = 0;
    }
    std::memcpy(bytes, &p, sizeof(p));
    return Status::success;
}

} // namespace pointProjection
