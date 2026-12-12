// GOG ArealMap.dll and Ngi32.dll g_FastProc + 0x2c / + 0x34.
namespace normal {

struct Packet {
    uint32_t rva, mxcsr, scratch, vector[3], output[3];
    uint16_t status;
    BYTE real[10];
    uint32_t guard, table[128];
};
static_assert(sizeof(Packet) == 564);

// Enter the self-contained table loop at 0x2ec0. Its epilogue expects
// the saved ESI above a return address and three disposable DWORDs.
__declspec(naked) void __stdcall seed(void*, DWORD, DWORD)
{
    __asm {
        mov eax, [esp+4]
        push esi
        jmp eax
    }
}

Status invoke(void* entry, BYTE* memory, BYTE* bytes, uint32_t& result)
{
    Packet p;
    std::memcpy(&p, bytes, sizeof(p));
    const bool inverse = p.rva == 0x24660 || p.rva == 0x1d6d0;
    if (!inverse && p.rva != 0x246b0 && p.rva != 0x1fdd0
            && p.rva != 0x1d7b0 && p.rva != 0x1d7f0) return Status::invalidEntry;
    if (p.mxcsr != 0x1f80 && p.mxcsr != 0x9f80) return Status::invalidPacket;
    auto ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!ngi) return Status::invalidMemory;
    const bool direct = memory == ngi + 0x3a058;
    const bool copy = entry == memory - 0x390e8 + 0x177d0;
    if (direct ? entry != ngi + p.rva
               : (inverse ? !copy && entry != memory - 0x390e8 + 0x17840
                          : entry != memory - 0x390e8 + 0x178a0)) return Status::invalidEntry;
    auto import = reinterpret_cast<BYTE**>(memory);
    auto slot = reinterpret_cast<BYTE**>(ngi + (inverse ? 0x3a084 : 0x3a08c));
    auto scratch = reinterpret_cast<uint32_t*>(ngi + 0x3722c);
    auto table = ngi + 0x39df8;
    DWORD protection = 0;
    AcquireSRWLockExclusive(&settingsLock);
    if (!direct && !VirtualProtect(import, 4, PAGE_READWRITE, &protection)) {
        ReleaseSRWLockExclusive(&settingsLock);
        return Status::importProtectionChangeFailed;
    }
    BYTE* oldImport = *import;
    BYTE* oldSlot = *slot;
    uint32_t oldScratch = *scratch, oldTable[128];
    std::memcpy(oldTable, table, sizeof(oldTable));
    BOOL restored = TRUE;
    result = 0;
    __try {
        seed(ngi + 0x2ec0, 0, 0);
        __asm fnclex
        *scratch = p.scratch;
        if (!direct) {
            *import = ngi + 0x3a058;
            *slot = ngi + p.rva;
        }
        __asm ldmxcsr p.mxcsr
        if (direct && inverse) {
            __asm {
                lea ecx, p.vector
                call entry
                fnstsw p.status
                fstp tbyte ptr p.real
            }
        } else if (!direct && copy) {
            using Copy = void* (__fastcall *)(uint32_t*, uint32_t*);
            void* dest = reinterpret_cast<Copy>(entry)(p.output, p.vector);
            __asm fnstsw p.status
            result = dest == p.output ? 24 : UINT32_MAX;
        } else {
            using InPlace = void (__fastcall *)(uint32_t*);
            reinterpret_cast<InPlace>(entry)(p.vector);
            __asm fnstsw p.status
        }
        __asm stmxcsr p.mxcsr
        p.scratch = *scratch;
        std::memcpy(p.table, table, sizeof(p.table));
    } __finally {
        std::memcpy(table, oldTable, sizeof(oldTable));
        *scratch = oldScratch;
        if (!direct) {
            *slot = oldSlot;
            *import = oldImport;
            DWORD ignored;
            restored = VirtualProtect(import, 4, protection, &ignored);
        }
        ReleaseSRWLockExclusive(&settingsLock);
    }
    if (!restored) return Status::importProtectionRestoreFailed;
    std::memcpy(bytes, &p, sizeof(p));
    return Status::success;
}

} // namespace normal
