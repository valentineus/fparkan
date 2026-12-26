namespace controlResource {

struct Provider {
    uintptr_t* table;
    uint32_t* words;
};

uint32_t __fastcall query(Provider* provider, uint32_t key, uint32_t selector, uint32_t* out)
{
    auto w = provider->words;
    ++w[12];
    w[13] = key;
    w[14] = selector;
    if (w[11]) {
        *out = w[2];
    }
    return w[10];
}

uint32_t __fastcall gate(uint32_t* device)
{
    auto w = reinterpret_cast<Provider*>(device[0x44 / 4])->words;
    ++w[15];
    return w[9];
}

// Preserve ST(0) before any conversion to binary32 or binary64.
void readReal(void* entry, uint32_t* device, uint32_t argument, BYTE* result)
{
    __asm {
        mov ecx, device
        push argument
        call entry
        mov edx, result
        fnstsw word ptr [edx+10]
        fstp tbyte ptr [edx]
    }
}

Status invoke(void* entry, BYTE* memory, BYTE* packet, uint16_t& control, uint32_t& value)
{
    const uint32_t rva = reinterpret_cast<uint32_t>(entry) - reinterpret_cast<uint32_t>(memory) + 0x3b18c;
    uint32_t w[36];
    std::memcpy(w, packet, sizeof(w));
    if ((rva == 0x21d00 && (w[8] & 0xff) >= 16) || (rva == 0x21820 && !w[11]) ||
        (rva == 0x265c0 && (w[8] > 1 || (w[8] == 1 && !w[11])))) {
        return Status::invalidPacket;
    }
    uintptr_t vt[4] = {0, 0, 0, reinterpret_cast<uintptr_t>(&query)};
    Provider provider{vt, w};
    uintptr_t methods[3] = {0, 0, reinterpret_cast<uintptr_t>(&gate)};
    uint32_t descriptor[9] = {};
    descriptor[8] = w[3];
    uint32_t profile[0x24 / 4] = {};
    uint32_t owner[0x470 / 4] = {};
    if (rva == 0x265c0) {
        if (w[8] == 1) {
            methods[2] = reinterpret_cast<uintptr_t>(reinterpret_cast<BYTE*>(entry) - 0x265c0 + 0x21820);
        }
        std::memcpy(profile + 0x18 / 4, w + 19, 12);
        owner[0x154 / 4] = w[6];
        std::memcpy(owner + 0x1c8 / 4, w + 16, 12);
        owner[0x46c / 4] = reinterpret_cast<uint32_t>(profile);
    }
    uint32_t device[0xa8 / 4] = {};
    device[0] = reinterpret_cast<uint32_t>(methods);
    device[1] = w[1];
    if (rva == 0x265c0) device[0x3c / 4] = reinterpret_cast<uint32_t>(owner);
    device[0x44 / 4] = reinterpret_cast<uint32_t>(&provider);
    device[0x48 / 4] = reinterpret_cast<uint32_t>(descriptor);
    device[0x4c / 4] = w[7];
    device[0x50 / 4] = w[0];
    std::memcpy(device + 0x54 / 4, w + 16, 64);
    device[0xa4 / 4] = w[4];
    uint32_t before[0xa8 / 4];
    std::memcpy(before, device, sizeof(device));
    uint32_t originalDescriptor[9];
    std::memcpy(originalDescriptor, descriptor, sizeof(descriptor));
    uint32_t originalOwner[0x470 / 4];
    uint32_t originalProfile[0x24 / 4];
    std::memcpy(originalOwner, owner, sizeof(owner));
    std::memcpy(originalProfile, profile, sizeof(profile));
    if (rva == 0x21820 || rva == 0x21890) {
        using Update = uint32_t (__thiscall *)(void*, uint32_t, uint32_t);
        using Gate = uint32_t (__thiscall *)(void*);
        value = rva == 0x21820 ? reinterpret_cast<Gate>(entry)(device)
            : reinterpret_cast<Update>(entry)(device, w[5], w[6]);
        uint16_t sw;
        __asm fnstsw sw
        std::memcpy(reinterpret_cast<BYTE*>(w) + 138, &sw, 2);
    } else if (rva == 0x21860 || rva == 0x2e540 || rva == 0x21d00 || rva == 0x265c0) {
        readReal(entry, device, rva == 0x21d00 ? w[8] : w[5], reinterpret_cast<BYTE*>(w + 32));
        value = 0;
    } else {
        return Status::invalidEntry;
    }
    control = readControlWord();
    w[7] = device[0x4c / 4];
    if (rva != 0x265c0) before[0x4c / 4] = w[7];
    if (std::memcmp(before, device, sizeof(device)) ||
        std::memcmp(originalDescriptor, descriptor, sizeof(descriptor)) ||
        std::memcmp(originalOwner, owner, sizeof(owner)) ||
        std::memcmp(originalProfile, profile, sizeof(profile)) ||
        provider.table != vt || provider.words != w) {
        return Status::invalidMemory;
    }
    std::memcpy(packet, w, sizeof(w));
    return Status::success;
}
} // namespace controlResource
