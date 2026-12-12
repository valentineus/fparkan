// Position the same 48-byte frame above the core's return address, below
// PUSH EDX and the pair return address, or below one additional CALL.
__declspec(naked) uint32_t __cdecl callRemainder(void*, BYTE*, FLOATING_SAVE_AREA*, uint32_t)
{
    __asm {
        push esi
        push edi
        push ebx
        push ebp
        sub esp, 60
        mov ebp, esp
        mov esi, [ebp+84]
        mov edi, ebp
        mov ecx, 12
        rep movsd
        mov esi, [ebp+84]
        mov edi, [ebp+88]
        frstor [edi]
        mov eax, [esi+48]
        mov edx, [esi+52]
        mov ebx, [esi+140]
        mov ecx, [esi+144]
        add esp, [ebp+92]
        call dword ptr [ebp+80]
        mov esp, ebp
        fnsave [edi]
        mov [esi+52], edx
        mov [esi+140], ebx
        mov [esi+144], ecx
        mov edi, esi
        mov esi, ebp
        mov ecx, 12
        rep movsd
        add esp, 60
        pop ebp
        pop ebx
        pop edi
        pop esi
        ret
    }
}

uint32_t remainderX87(void* entry, BYTE* packet, uint32_t abi)
{
    FLOATING_SAVE_AREA fp = {};
    fp.ControlWord = 0x007f;
    std::memcpy(&fp.StatusWord, packet + 56, 2);
    std::memcpy(&fp.TagWord, packet + 58, 2);
    std::memcpy(fp.RegisterArea, packet + 60, 80);
    const uint32_t offset = abi == remCoreAbi ? 0 : abi == remPairAbi ? 56 : 60;
    const auto result = callRemainder(entry, packet, &fp, offset);
    std::memcpy(packet + 56, &fp.StatusWord, 2);
    std::memcpy(packet + 58, &fp.TagWord, 2);
    std::memcpy(packet + 60, fp.RegisterArea, 80);
    std::memcpy(packet + 148, &fp.ControlWord, 2);
    return result;
}
