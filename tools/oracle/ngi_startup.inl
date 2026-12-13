// Ngi32.dll startup-path functions called one at a time: processor detection
// 0x15a90; the driver enumeration callbacks 0x4bd0, 0x5030, 0x5040, 0x51d0,
// 0x5280; the exports 0x4a80, 0x5410, 0x5460, 0x55e0, 0x5640; the renderer
// construction helpers 0x66c0, 0x6880, 0x8fa0, 0x9130. The memory RVA is
// .data 0x3a460, the renderer singleton.
//
// Heap blocks, descriptors, strings and the renderer object live in a
// 0x3000-byte arena committed at the fixed address 0x3e000000, so every
// pointer in the packet is the address the original sees. CRT operator new
// (0x2a8b0) and operator delete (0x2a78a) are patched with a JMP to logging
// hooks: new returns the scripted reply of its log row and fills the block
// with 0xbaadf00d. GetSystemInfo and GetVersionExA go through patched IAT
// slots. The four CPUID instructions of 0x15a90 are replaced by INT3, NOP and
// answered from the packet in a vectored exception handler; with `fault` set,
// MOVLHPS at 0x15b91 is replaced by UD2, NOP, so its own __try handler runs
// (the IAT slot of RtlUnwind gets kernel32's for the unwind). Every byte and
// slot is restored after the call. Fake IDirectDraw7 (EnumDisplayModes +0x20,
// GetDeviceIdentifier +0x6c) and renderer (AddRef +0x08) objects log and
// return scripted values.
//
// Packet, 4352 little-endian words (word index: field):
//   0      rva       function RVA, must equal the entry
//   1      ecx       ECX (raw, 0 when unused)
//   2      edx       EDX (raw, 0 when unused)
//   3..6   args      stack arguments, args[0] first; unused ones 0
//   7      eax       out: EAX, fake objects as handles
//   8..10  x87       in/out control (cw & 0xe0c0 == 0x40), status, tag word
//   11..30 st        in/out x87 register image (FNSAVE order)
//   31..42 globals   in/out .data 0x3a460 renderer (0 or handle), 0x3a464
//                    HRESULT, 0x3a468 chip bytes, 0x3a470 software head,
//                    0x3a474 hardware head, 0x3a478 driver, 0x3a47c count,
//                    0x3a480 IDirectDraw7 (0 or handle), 0x3a484 filter (image
//                    VAs as 0x10000000 + RVA), 0x3a498 mode array, 0x34470
//                    selected index, 0x340ec UseFirstCard
//   43     calls     out: log rows (in: 0)
//   44     modes     display modes EnumDisplayModes offers (at most 6)
//   45     fault     0x15a90: 1 = MOVLHPS raises #UD
//   46     identify  1 = GetDeviceIdentifier writes `ident`
//   47     arena     must be 0x3e000000
//   48..63 cpuid     EAX, EBX, ECX, EDX of leaves 0, 1, 0x80000000, 0x80000001
//   64..72 sysinfo   SYSTEM_INFO written by GetSystemInfo
//   73..109 version  OSVERSIONINFOA written by GetVersionExA
//   110..141 replies return value of log row i (operator new: the block)
//   142..327 descs   six DDSURFACEDESC2 offered by EnumDisplayModes
//   328..595 ident   DDDEVICEIDENTIFIER2 buffer image (0x430 bytes)
//   596..748 formats in/out texture-format table .data 0x34478 (9 x 0x44)
//   749..796 blocks  24 (address, bytes) heap blocks; not read here
//   797..1023 pad    must be 0
//   1024..4095 memory in/out arena image
//   4096..4351 log   32 rows of 8 words, in: all 0. Row: object handle (0 for
//                    a hook), vtable offset or hook id (IAT RVA, 0x2a8b0 new,
//                    0x2a78a delete, 0xa20f CPUID), then six argument words.
//
// Stack pointers are reported as 0x00d00000 | (ESP at the CALL - address).
namespace ngiStartup {

using Word = uint32_t;
constexpr Word anchorRva = 0x3a460;
constexpr Word memoryLength = 0x3a4a0 - anchorRva;
constexpr Word arenaBase = 0x3e000000;
constexpr Word arenaBytes = 0x3000;
constexpr Word imageVa = 0x10000000;
constexpr Word imageBytes = 0x43000;
constexpr Word stackTag = 0x00d00000;
constexpr Word stackWindow = 0x1000;
constexpr Word rowLimit = 32;
constexpr Word rowWords = 8;
constexpr Word modeLimit = 6;
constexpr Word newRva = 0x2a8b0;
constexpr Word deleteRva = 0x2a78a;
constexpr Word versionRva = 0x31088;
constexpr Word systemInfoRva = 0x3108c;
constexpr Word unwindRva = 0x310f8;
constexpr Word cpuidId = 0xa20f;
constexpr Word cpuidSites[] = {0x15aef, 0x15b02, 0x15be0, 0x15bf3};
constexpr Word probeSite = 0x15b91;
constexpr Word formatRva = 0x34478;
constexpr Word formatWords = 9 * 0x44 / 4;

struct alignas(16) Packet {
    Word rva, ecx, edx, args[4], eax, control, status, tags, st[20];
    Word renderer, hresult, chips, software, hardware, driverPtr, count, draw, filter, modes, selected,
        useFirst;
    Word calls, modeCount, fault, identify, arena;
    Word cpuid[16], sysinfo[9], version[37], replies[rowLimit], descs[modeLimit][31], ident[0x430 / 4];
    Word formats[formatWords], blocks[48], pad[227];
    Word memory[arenaBytes / 4];
    Word log[rowLimit][rowWords];
};
static_assert(sizeof(Packet) == 4352 * sizeof(Word) && offsetof(Packet, renderer) == 31 * sizeof(Word)
    && offsetof(Packet, calls) == 43 * sizeof(Word) && offsetof(Packet, cpuid) == 48 * sizeof(Word)
    && offsetof(Packet, replies) == 110 * sizeof(Word) && offsetof(Packet, descs) == 142 * sizeof(Word)
    && offsetof(Packet, ident) == 328 * sizeof(Word) && offsetof(Packet, formats) == 596 * sizeof(Word)
    && offsetof(Packet, blocks) == 749 * sizeof(Word) && offsetof(Packet, memory) == 1024 * sizeof(Word)
    && offsetof(Packet, log) == 4096 * sizeof(Word));

// Global slots in packet order (words 31..42).
constexpr Word globalRvas[] = {0x3a460, 0x3a464, 0x3a468, 0x3a470, 0x3a474, 0x3a478, 0x3a47c, 0x3a480,
    0x3a484, 0x3a498, 0x34470, 0x340ec};
constexpr Word rendererSlot = 0, drawSlot = 7, filterSlot = 8;

// Stack argument count and whether ECX/EDX carry an argument.
struct Method {
    Word rva, count, ecx, edx;
};

constexpr Method methods[] = {
    {0x15a90, 0, 0, 0}, {0x4bd0, 0, 1, 0}, {0x5030, 0, 1, 0}, {0x5040, 4, 0, 0}, {0x51d0, 2, 0, 0},
    {0x5280, 0, 1, 1}, {0x4a80, 2, 0, 0}, {0x5410, 1, 0, 0}, {0x5460, 1, 0, 0}, {0x55e0, 2, 0, 0},
    {0x5640, 0, 0, 0}, {0x8fa0, 2, 0, 0}, {0x9130, 2, 0, 0}, {0x66c0, 1, 1, 0}, {0x6880, 0, 1, 0},
};

struct Fake {
    void** vtable;
    Word handle;
};

struct Context {
    Packet* p;
    Word base, espAtCall;
    Fake draw, renderer;
    bool bad;
};

thread_local Context* active;

Word address(const void* pointer) { return reinterpret_cast<Word>(pointer); }

bool inArena(Word v, Word bytes)
{
    return v >= arenaBase && bytes <= arenaBytes && v - arenaBase <= arenaBytes - bytes;
}

// Fake objects as their handles.
Word reportObject(Word v)
{
    const auto& c = *active;
    if (v && v == address(&c.draw)) return c.draw.handle;
    if (v && v == address(&c.renderer)) return c.renderer.handle;
    return v;
}

// Pointer arguments: fake objects as handles, the caller's stack as a tag.
Word report(Word v)
{
    const auto& c = *active;
    if (v && v < c.espAtCall && c.espAtCall - v <= stackWindow) return stackTag | (c.espAtCall - v);
    return reportObject(v);
}

Word reportCode(Word base, Word v) { return v - base < imageBytes ? imageVa + (v - base) : v; }
Word placeCode(Word base, Word v) { return v - imageVa < imageBytes ? base + (v - imageVa) : v; }

// Log row index, or rowLimit after an overflow.
Word row(Word handle, Word offset, Word a0 = 0, Word a1 = 0, Word a2 = 0, Word a3 = 0)
{
    auto& c = *active;
    auto& p = *c.p;
    const Word i = p.calls++;
    if (i >= rowLimit) {
        c.bad = true;
        return rowLimit;
    }
    const Word r[rowWords] = {handle, offset, a0, a1, a2, a3};
    std::memcpy(p.log[i], r, sizeof(r));
    return i;
}

Word reply(Word i) { return i < rowLimit ? active->p->replies[i] : 0; }

// IDirectDraw7::EnumDisplayModes. Row word 6: modes offered before the
// callback returned 0 or the list ended.
Word __stdcall enumModes(Fake* self, Word flags, Word* desc, Word context, Word callback)
{
    auto& p = *active->p;
    const Word i = row(self->handle, 0x20, flags, report(address(desc)), context,
        reportCode(active->base, callback));
    using Callback = Word (__stdcall *)(Word*, Word);
    Word offered = 0;
    for (Word k = 0; k < p.modeCount; ++k) {
        Word mode[31];
        std::memcpy(mode, p.descs[k], sizeof(mode));
        ++offered;
        if (!reinterpret_cast<Callback>(callback)(mode, context)) break;
    }
    if (i < rowLimit) p.log[i][6] = offered;
    return reply(i);
}

// IDirectDraw7::GetDeviceIdentifier
Word __stdcall deviceIdentifier(Fake* self, Word* ident, Word flags)
{
    const Word i = row(self->handle, 0x6c, report(address(ident)), flags);
    if (active->p->identify) std::memcpy(ident, active->p->ident, sizeof(active->p->ident));
    return reply(i);
}

// Renderer vtable +0x08, called with ECX = this.
Word __fastcall addRef(Fake* self) { return reply(row(self->handle, 0x08)); }

Word __cdecl operatorNew(Word size)
{
    auto& c = *active;
    const Word i = row(0, newRva, size);
    const Word block = reply(i);
    if (i < rowLimit) c.p->log[i][3] = block;
    if (!block) return 0;
    if (size > arenaBytes || block % 4 || !inArena(block, (size + 3) & ~Word{3})) {
        c.bad = true;
        return 0;
    }
    for (Word k = 0; k < (size + 3) / 4; ++k) reinterpret_cast<Word*>(block)[k] = 0xbaadf00d;
    return block;
}

void __cdecl operatorDelete(Word block) { row(0, deleteRva, block); }

void __stdcall systemInfo(Word* info)
{
    row(0, systemInfoRva, report(address(info)));
    std::memcpy(info, active->p->sysinfo, sizeof(active->p->sysinfo));
}

Word __stdcall versionEx(Word* info)
{
    const Word i = row(0, versionRva, report(address(info)), info[0]);
    std::memcpy(info, active->p->version, sizeof(active->p->version));
    return reply(i);
}

LONG CALLBACK trap(EXCEPTION_POINTERS* e)
{
    auto* c = active;
    if (!c || e->ExceptionRecord->ExceptionCode != EXCEPTION_BREAKPOINT) return EXCEPTION_CONTINUE_SEARCH;
    const Word at = address(e->ExceptionRecord->ExceptionAddress);
    bool site = false;
    for (Word s : cpuidSites) site |= at == c->base + s;
    if (!site) return EXCEPTION_CONTINUE_SEARCH;
    auto* x = e->ContextRecord;
    const Word leaf = x->Eax;
    row(0, cpuidId, leaf);
    Word slot = leaf == 0 ? 0 : leaf == 1 ? 1 : leaf == 0x80000000 ? 2 : leaf == 0x80000001 ? 3 : 4;
    if (slot == 4) {
        c->bad = true;
        slot = 0;
    }
    const Word* r = c->p->cpuid + slot * 4;
    x->Eax = r[0];
    x->Ebx = r[1];
    x->Ecx = r[2];
    x->Edx = r[3];
    x->Eip = at + 2;
    return EXCEPTION_CONTINUE_EXECUTION;
}

const Method* find(Word rva)
{
    for (const auto& m : methods)
        if (m.rva == rva) return &m;
    return nullptr;
}

bool valid(const Method& m, const Packet& p)
{
    if (p.calls || (p.control & 0xffff0000) || (p.control & 0xe0c0) != 0x40 || (p.status & 0xffff8080)
        || (p.tags & 0xffff0000) || p.arena != arenaBase || p.modeCount > modeLimit || p.fault > 1
        || p.identify > 1 || (p.fault && m.rva != 0x15a90))
        return false;
    for (Word w : p.pad)
        if (w) return false;
    for (Word i = 0; i < rowLimit; ++i)
        for (Word j = 0; j < rowWords; ++j)
            if (p.log[i][j]) return false;
    if ((!m.ecx && p.ecx) || (!m.edx && p.edx)) return false;
    for (Word i = m.count; i < 4; ++i)
        if (p.args[i]) return false;
    // Pointer arguments must lie in the arena.
    const Word* a = p.args;
    switch (m.rva) {
    case 0x4bd0:
    case 0x5030: return inArena(p.ecx, 0xec);
    case 0x5040: return inArena(a[1], 0x27) && inArena(a[2], 0xec) && inArena(a[3], 0x51c);
    case 0x51d0: return inArena(a[0], 0x7c) && inArena(a[1], 0x51c);
    case 0x5280: return inArena(p.edx, 0x51c);
    case 0x4a80: return inArena(a[1], 4);
    case 0x55e0: return !a[1] || inArena(a[1], 4);
    case 0x8fa0: return inArena(a[0], 0x20);
    case 0x9130: return inArena(a[0], 0x20) && inArena(a[1], 0x20);
    case 0x66c0: return inArena(p.ecx, 0x8cc) && inArena(a[0], 0x2c);
    case 0x6880: return inArena(p.ecx, 0x8cc);
    default: return true;
    }
}

__declspec(noinline) Word callEntry(void* target, Word ecxValue, Word edxValue, const Word* stack, Word count,
    FLOATING_SAVE_AREA* fp, Word* espAtCall, Word* moved)
{
    Word result, delta;
    uint16_t gameControl = 0x007f;
    __asm {
        mov esi, esp
        mov edi, stack
        mov ecx, count
    push_next:
        test ecx, ecx
        jz pushed
        dec ecx
        push dword ptr [edi + ecx*4]
        jmp push_next
    pushed:
        mov eax, espAtCall
        mov [eax], esp
        mov ecx, ecxValue
        mov edx, edxValue
        mov eax, fp
        frstor [eax]
        xor eax, eax
        call target
        mov edx, esp
        mov esp, esi
        sub edx, esi
        mov delta, edx
        mov result, eax
        mov eax, fp
        fnsave [eax]
        fldcw gameControl
    }
    *moved = delta;
    return result;
}

Status guardedCall(void* target, const Packet& p, Word count, FLOATING_SAVE_AREA* fp, Word* espAtCall,
    Word& eax)
{
    Word moved = 0;
    __try {
        eax = callEntry(target, p.ecx, p.edx, p.args, count, fp, espAtCall, &moved);
    } __except (GetExceptionCode() == EXCEPTION_ACCESS_VIOLATION ? EXCEPTION_EXECUTE_HANDLER
            : EXCEPTION_CONTINUE_SEARCH) {
        return Status::invalidEntry;
    }
    return moved ? Status::invalidEntry : Status::success;
}

struct Patch {
    Word rva, length;
    BYTE bytes[5], saved[5];
    DWORD protection;
};

Patch jump(Word base, Word rva, const void* hook)
{
    Patch patch = {rva, 5, {0xe9}};
    const Word rel = address(hook) - (base + rva + 5);
    std::memcpy(patch.bytes + 1, &rel, sizeof(rel));
    return patch;
}

Status invoke(void* entry, BYTE* memory, BYTE* bytes, Word& value)
{
    Packet p;
    std::memcpy(&p, bytes, sizeof(p));
    const Word base = address(memory) - anchorRva;
    const Word rva = address(entry) - base;
    const Method* m = find(rva);
    if (!m || rva != p.rva) return Status::invalidEntry;
    if (!valid(*m, p)) return Status::invalidPacket;

    void* arena = VirtualAlloc(reinterpret_cast<void*>(arenaBase), arenaBytes, MEM_RESERVE | MEM_COMMIT,
        PAGE_READWRITE);
    if (address(arena) != arenaBase) {
        if (arena) VirtualFree(arena, 0, MEM_RELEASE);
        return Status::invalidMemory;
    }
    std::memcpy(arena, p.memory, arenaBytes);

    void* drawVtable[0x6c / sizeof(Word) + 1] = {};
    drawVtable[0x20 / 4] = reinterpret_cast<void*>(&enumModes);
    drawVtable[0x6c / 4] = reinterpret_cast<void*>(&deviceIdentifier);
    void* rendererVtable[3] = {};
    rendererVtable[2] = reinterpret_cast<void*>(&addRef);

    Context c = {};
    c.p = &p;
    c.base = base;
    c.draw = {drawVtable, p.draw};
    c.renderer = {rendererVtable, p.renderer};

    FLOATING_SAVE_AREA fp = {};
    fp.ControlWord = p.control;
    fp.StatusWord = p.status;
    fp.TagWord = p.tags;
    std::memcpy(fp.RegisterArea, p.st, sizeof(p.st));

    auto global = [&](Word at) -> Word& { return *reinterpret_cast<Word*>(base + at); };
    constexpr Word globalCount = _countof(globalRvas);
    Word* inputs = &p.renderer;
    Word savedGlobals[globalCount], savedFormats[formatWords];
    for (Word i = 0; i < globalCount; ++i) savedGlobals[i] = global(globalRvas[i]);
    std::memcpy(savedFormats, &global(formatRva), sizeof(savedFormats));

    // Code patches: the CRT allocator always, CPUID and MOVLHPS for 0x15a90.
    Patch patches[7];
    Word patchCount = 0;
    patches[patchCount++] = jump(base, newRva, &operatorNew);
    patches[patchCount++] = jump(base, deleteRva, &operatorDelete);
    if (rva == 0x15a90) {
        for (Word s : cpuidSites) patches[patchCount++] = {s, 2, {0xcc, 0x90}};
        if (p.fault) patches[patchCount++] = {probeSite, 3, {0x0f, 0x0b, 0x90}};
    }
    const Word slotRvas[] = {versionRva, systemInfoRva, unwindRva};
    const Word hooks[] = {address(&versionEx), address(&systemInfo),
        address(GetProcAddress(GetModuleHandleW(L"kernel32.dll"), "RtlUnwind"))};
    Word oldSlots[3] = {};
    auto slot = [&](Word i) -> Word& { return global(slotRvas[i]); };
    const Word slotBytes = unwindRva + sizeof(Word) - versionRva;
    DWORD slotProtection, discarded;
    if (!hooks[2]) {
        VirtualFree(arena, 0, MEM_RELEASE);
        return Status::importProtectionChangeFailed;
    }
    if (!VirtualProtect(&slot(0), slotBytes, PAGE_READWRITE, &slotProtection)) {
        VirtualFree(arena, 0, MEM_RELEASE);
        return Status::importProtectionChangeFailed;
    }
    Word patched = 0;
    bool protectionFailed = false;
    for (; patched < patchCount; ++patched) {
        auto& patch = patches[patched];
        if (!VirtualProtect(reinterpret_cast<void*>(base + patch.rva), patch.length, PAGE_EXECUTE_READWRITE,
                &patch.protection)) {
            protectionFailed = true;
            break;
        }
        std::memcpy(patch.saved, reinterpret_cast<void*>(base + patch.rva), patch.length);
        std::memcpy(reinterpret_cast<void*>(base + patch.rva), patch.bytes, patch.length);
    }
    FlushInstructionCache(GetCurrentProcess(), nullptr, 0);

    Status status = protectionFailed ? Status::importProtectionChangeFailed : Status::success;
    Word eax = 0;
    BOOL restored = TRUE;
    void* handler = nullptr;
    auto* savedActive = active;
    __try {
        if (status == Status::success) {
            active = &c;
            for (Word i = 0; i < 3; ++i) {
                oldSlots[i] = slot(i);
                slot(i) = hooks[i];
            }
            for (Word i = 0; i < globalCount; ++i) global(globalRvas[i]) = inputs[i];
            global(globalRvas[rendererSlot]) = p.renderer ? address(&c.renderer) : 0;
            global(globalRvas[drawSlot]) = p.draw ? address(&c.draw) : 0;
            global(globalRvas[filterSlot]) = placeCode(base, p.filter);
            std::memcpy(&global(formatRva), p.formats, sizeof(p.formats));
            if (rva == 0x15a90) handler = AddVectoredExceptionHandler(1, &trap);

            status = guardedCall(entry, p, m->count, &fp, &c.espAtCall, eax);

            for (Word i = 0; i < globalCount; ++i) inputs[i] = global(globalRvas[i]);
            p.renderer = reportObject(p.renderer);
            p.draw = reportObject(p.draw);
            p.filter = reportCode(base, p.filter);
            std::memcpy(p.formats, &global(formatRva), sizeof(p.formats));
            std::memcpy(p.memory, arena, arenaBytes);
            p.eax = reportObject(eax);
        }
    } __finally {
        if (handler) RemoveVectoredExceptionHandler(handler);
        for (Word i = 0; i < 3; ++i)
            if (slot(i) == hooks[i]) slot(i) = oldSlots[i];
        restored = VirtualProtect(&slot(0), slotBytes, slotProtection, &discarded);
        while (patched) {
            auto& patch = patches[--patched];
            std::memcpy(reinterpret_cast<void*>(base + patch.rva), patch.saved, patch.length);
            DWORD old;
            restored &= VirtualProtect(reinterpret_cast<void*>(base + patch.rva), patch.length,
                patch.protection, &old);
        }
        FlushInstructionCache(GetCurrentProcess(), nullptr, 0);
        for (Word i = 0; i < globalCount; ++i) global(globalRvas[i]) = savedGlobals[i];
        std::memcpy(&global(formatRva), savedFormats, sizeof(savedFormats));
        VirtualFree(arena, 0, MEM_RELEASE);
        active = savedActive;
    }
    if (status != Status::success) return status;
    if (!restored) return Status::importProtectionRestoreFailed;
    if (c.bad) return Status::invalidPacket;

    p.control = fp.ControlWord & 0xffff;
    p.status = fp.StatusWord & 0xffff;
    p.tags = fp.TagWord & 0xffff;
    std::memcpy(p.st, fp.RegisterArea, sizeof(p.st));
    value = p.eax;
    std::memcpy(bytes, &p, sizeof(p));
    return Status::success;
}

} // namespace ngiStartup
