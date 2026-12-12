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
