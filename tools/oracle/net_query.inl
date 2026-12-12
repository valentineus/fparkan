// GOG Net.dll, vtable 0xe6d8 installed by 0x4990. World3D calls slots
// +0x3c and +0x30 with the output word outside the 0x3a44-byte object.
Status netQuery(void* entry, BYTE* table, BYTE* packet, uint32_t& result)
{
    auto base = table - 0xe6d8;
    auto methods = reinterpret_cast<void**>(table);
    if (entry != base + 0x6150 && entry != base + 0x4ac0) return Status::invalidEntry;
    auto method = methods[entry == base + 0x6150 ? 0x3c / 4 : 0x30 / 4];
    if (method != entry) return Status::invalidEntry;
    auto object = packet + 16;
    uint32_t tableRva;
    std::memcpy(&tableRva, object, 4);
    if (tableRva != 0xe6d8) return Status::invalidPacket;
    std::memcpy(object, &table, 4);
    uint32_t returned;
    __asm {
        mov ecx, object
        mov edx, packet
        mov eax, [edx+4]
        add edx, 8
        call method
        mov returned, eax
    }
    if (std::memcmp(object, &table, 4) != 0) return Status::invalidMemory;
    std::memcpy(object, &tableRva, 4);
    result = returned;
    return Status::success;
}
