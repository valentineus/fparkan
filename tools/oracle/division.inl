// The core sees the same 44 bytes at ESP+4 on each of the three paths.
// The two wrapper pairs allocate them after CALL or after CALL and PUSH EAX.
__declspec(naked) uint32_t __cdecl dividePair(void*, BYTE*, uint32_t)
{
    __asm {
        push esi
        push edi
        push ebx
        push ebp
        sub esp, 52
        mov ebp, esp
        mov ebx, [ebp+76]
        mov esi, ebx
        mov edi, ebp
        mov ecx, 11
        rep movsd
        mov edi, [ebp+72]
        mov eax, [ebx+64]
        mov ecx, [ebp+80]
        test ecx, ecx
        jz invokeEntry
        fld tbyte ptr [ebx+54]
        fld tbyte ptr [ebx+44]
        lea esp, [ebp+48]
        cmp ecx, 1
        je invokeEntry
        add esp, 4
    invokeEntry:
        call edi
        mov esp, ebp
        fnstsw word ptr [ebx+82]
        fstp tbyte ptr [ebx+72]
        mov esi, ebp
        mov edi, ebx
        mov ecx, 11
        rep movsd
        add esp, 52
        pop ebp
        pop ebx
        pop edi
        pop esi
        ret
    }
}

// FNSAVE/FRSTOR use the first 108 bytes of the x86 exception context's
// FloatSave area. Keep even the former values of now-empty registers.
static_assert(offsetof(FLOATING_SAVE_AREA, RegisterArea) == 28);
__declspec(naked) uint32_t __cdecl callDivideSwitch(void*, BYTE*, FLOATING_SAVE_AREA*)
{
    __asm {
        push esi
        push edi
        push ebx
        push ebp
        sub esp, 48
        mov ebp, esp
        mov ebx, [ebp+72]
        mov esi, ebx
        mov edi, ebp
        mov ecx, 11
        rep movsd
        mov edi, [ebp+76]
        frstor [edi]
        mov eax, [ebx+44]
        add esp, 48
        call dword ptr [ebp+68]
        mov esp, ebp
        fnsave [edi]
        mov esi, ebp
        mov edi, ebx
        mov ecx, 11
        rep movsd
        add esp, 48
        pop ebp
        pop ebx
        pop edi
        pop esi
        ret
    }
}

// Only accept the INT 6 at the end of the selected five-byte branch.
// Its ADD ESP,44 has already released the untouched scratch space.
int divideFault(EXCEPTION_POINTERS* info, BYTE* entry, BYTE* packet,
    FLOATING_SAVE_AREA& fp, uint32_t& result)
{
    const auto* exception = info->ExceptionRecord;
    const auto* context = info->ContextRecord;
    const unsigned selector = packet[44] & 63;
    if ((selector & 7) != 1 && (selector & 7) != 3) return EXCEPTION_CONTINUE_SEARCH;
    BYTE* table;
    std::memcpy(&table, entry + 9, sizeof(table));
    BYTE* pc;
    std::memcpy(&pc, table + 4 * selector, sizeof(pc));
    pc += 3;
    if (exception->ExceptionAddress != pc || pc[0] != 0xcd || pc[1] != 6
            || !(context->ContextFlags & (CONTEXT_EXTENDED_REGISTERS & 0xffff))) {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    // WOW64 can report a nonempty R0 in FloatSave.TagWord even when the
    // FXSAVE bitmap says R0 is empty. Use one source for the entire image.
    const BYTE* fx = context->ExtendedRegisters;
    fp = {};
    std::memcpy(&fp.ControlWord, fx, 2);
    std::memcpy(&fp.StatusWord, fx + 2, 2);
    for (unsigned i = 0; i < 8; ++i) {
        if ((fx[4] & (1u << i)) == 0) fp.TagWord |= 3u << (2 * i);
        std::memcpy(fp.RegisterArea + 10 * i, fx + 32 + 16 * i, 10);
    }
    result = context->Eax;
    const auto offset = static_cast<uint32_t>(pc - entry);
    std::memcpy(packet + 132, &exception->ExceptionCode, 4);
    std::memcpy(packet + 136, &offset, 4);
    return EXCEPTION_EXECUTE_HANDLER;
}

uint32_t divideSwitch(void* entry, BYTE* packet, uint16_t& control)
{
    FLOATING_SAVE_AREA fp = {};
    fp.ControlWord = 0x007f;
    std::memcpy(&fp.StatusWord, packet + 48, 2);
    std::memcpy(&fp.TagWord, packet + 50, 2);
    std::memcpy(fp.RegisterArea, packet + 52, 80);
    std::memset(packet + 132, 0, 8);
    uint32_t result = 0;
    __try {
        result = callDivideSwitch(entry, packet, &fp);
    } __except (divideFault(GetExceptionInformation(), static_cast<BYTE*>(entry), packet, fp, result)) {
        // Recover the full two-bit tags for nonempty registers.
        __asm {
            frstor fp
            fnsave fp
        }
    }
    control = static_cast<uint16_t>(fp.ControlWord);
    std::memcpy(packet + 48, &fp.StatusWord, 2);
    std::memcpy(packet + 50, &fp.TagWord, 2);
    std::memcpy(packet + 52, fp.RegisterArea, 80);
    return result;
}

// The operand starts at ESP+68 in the prepared image. The callee removes
// four or eight bytes. Measure that distance before restoring the host ESP.
__declspec(naked) uint32_t __cdecl callDivideMemory(void*, BYTE*, FLOATING_SAVE_AREA*, BYTE*)
{
    __asm {
        push esi
        push edi
        push ebx
        push ebp
        sub esp, 76
        mov ebp, esp
        mov esi, [ebp+108]
        mov edi, esp
        mov ecx, 19
        rep movsd
        mov ebx, [ebp+100]
        mov edi, [ebp+104]
        frstor [edi]
        mov eax, [ebx+56]
        add esp, 68
        call dword ptr [ebp+96]
        mov ecx, esp
        mov esp, ebp
        fnsave [edi]
        sub ecx, ebp
        sub ecx, 68
        mov [ebx+152], ecx
        mov esi, ebp
        mov edi, [ebp+108]
        mov ecx, 19
        rep movsd
        add esp, 76
        pop ebp
        pop ebx
        pop edi
        pop esi
        ret
    }
}

uint32_t divideMemory(void* entry, BYTE* packet, uint16_t& control)
{
    FLOATING_SAVE_AREA fp = {};
    fp.ControlWord = 0x007f;
    std::memcpy(&fp.StatusWord, packet + 60, 2);
    std::memcpy(&fp.TagWord, packet + 62, 2);
    std::memcpy(fp.RegisterArea, packet + 64, 80);

    // Below the saved EAX: optional 12-byte spill, return address of the
    // register-pair call, then 44 bytes of its scratch space.
    BYTE image[76] = {};
    const bool spill = (fp.StatusWord & 0x3800) == 0;
    BYTE* frame = image + (spill ? 0 : 12);
    std::memcpy(frame, packet, 44);
    if (spill) std::memcpy(image + 48, packet + 44, 12);
    std::memcpy(image + 68, packet + 144, 8);
    const auto result = callDivideMemory(entry, packet, &fp, image);
    std::memcpy(packet, frame, 44);
    if (spill) std::memcpy(packet + 44, image + 48, 12);
    std::memcpy(packet + 144, image + 68, 8);
    control = static_cast<uint16_t>(fp.ControlWord);
    std::memcpy(packet + 60, &fp.StatusWord, 2);
    std::memcpy(packet + 62, &fp.TagWord, 2);
    std::memcpy(packet + 64, fp.RegisterArea, 80);
    return result;
}
