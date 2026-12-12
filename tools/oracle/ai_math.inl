namespace aiMath {

// The common exit at 0x23d1e expects the saved DWORD above the return address.
__declspec(naked) void enterRestore()
{
    __asm {
        push edx
        jmp eax
    }
}

// Input: ten bytes for ST(0), a double or a stack word, then an extra
// register at +12. Output: register or stack word, SW, CW, ST(0), flags.
uint32_t invoke(uint32_t abi, void* entry, BYTE* packet)
{
    uint32_t result = 0;
    uint32_t flags;
    if (abi == aiLoadAbi) {
        __asm {
            mov edx, packet
            mov ecx, [edx+12]
            call entry
            pushfd
            pop flags
            mov result, eax
            mov edx, packet
            mov [edx+16], ecx
        }
    } else if (abi == aiClassAbi) {
        __asm {
            mov edx, packet
            push dword ptr [edx+4]
            push dword ptr [edx]
            call entry
            pushfd
            pop flags
            mov result, eax
            add esp, 8
        }
    } else if (abi == aiControlAbi) {
        __asm {
            mov eax, packet
            push dword ptr [eax]
            call entry
            mov result, edx
            mov eax, packet
            pop dword ptr [eax+16]
        }
    } else if (abi == aiRestoreAbi) {
        __asm {
            mov edx, packet
            fldcw word ptr [edx+12]
            mov edx, [edx]
            mov eax, entry
            call enterRestore
            mov result, edx
        }
    } else if (abi == aiNanAbi) {
        __asm {
            mov edx, packet
            fld tbyte ptr [edx]
            mov eax, [edx+12]
            call entry
            mov result, eax
        }
    } else {
        // Check that the exponent is consumed and the base below it survives.
        __asm {
            mov edx, packet
            fld1
            fld tbyte ptr [edx]
            mov ecx, [edx+12]
            call entry
            movzx eax, ax
            mov result, eax
            mov edx, packet
            mov [edx+16], ecx
        }
    }
    __asm {
        mov edx, packet
        fnstsw word ptr [edx+20]
        fnstcw word ptr [edx+22]
    }
    if (abi == aiLoadAbi || abi == aiNanAbi || abi == aiParityAbi) {
        __asm {
            mov edx, packet
            fstp tbyte ptr [edx+24]
        }
    }
    if (abi == aiLoadAbi || abi == aiClassAbi) {
        // TEST leaves AF undefined. Capture CF, PF, ZF, SF and OF.
        const uint16_t condition = static_cast<uint16_t>(flags & 0x8c5);
        std::memcpy(packet + 34, &condition, sizeof(condition));
    }
    if (abi == aiControlAbi || abi == aiRestoreAbi) {
        const uint16_t game = 0x007f;
        __asm fldcw game
    }
    return result;
}

} // namespace aiMath
