namespace behaviorValue {

Status invoke(void* entry, BYTE* scratch, BYTE* packet, uint32_t& value)
{
    const auto rva = reinterpret_cast<uint32_t>(entry) - reinterpret_cast<uint32_t>(scratch) + 0x5d0e0;
    const bool real = rva == 0x466f0 || rva == 0x46760;
    if (!real && rva != 0x45e30 && rva != 0x46890 && rva != 0x468e0 && rva != 0x46930) {
        return Status::invalidEntry;
    }
    // Raw 0x38-byte receiver, external operand, stack argument, scratch,
    // status before popping ST(0), 80-bit result and two guard words.
    uint32_t offset;
    std::memcpy(&offset, packet + (rva == 0x45e30 ? 64 : 40), 4);
    if (offset != 48 && offset != 52 && offset != 56) return Status::invalidPacket;
    BYTE* operand = packet + offset;
    if (rva == 0x46930) std::memcpy(packet + 40, &operand, 4);
    BYTE saved[8];
    std::memcpy(saved, scratch, 8);
    std::memcpy(scratch, packet + 68, 8);
    uint32_t eaxOut;
    __asm {
        mov ecx, packet
        cmp rva, 45e30h
        jne invokeReader
        push operand
    invokeReader:
        call entry
        mov eaxOut, eax
        mov edx, packet
        fnstsw word ptr [edx+76]
        cmp real, 0
        je done
        fstp tbyte ptr [edx+78]
    done:
    }
    value = real ? 0 : eaxOut;
    std::memcpy(packet + 68, scratch, 8);
    std::memcpy(scratch, saved, 8);
    if (rva == 0x46930) {
        uint32_t address;
        std::memcpy(&address, packet + 40, 4);
        address -= reinterpret_cast<uint32_t>(packet);
        std::memcpy(packet + 40, &address, 4);
    }
    return Status::success;
}

} // namespace behaviorValue
