namespace commandLink {

struct Interface {
    uintptr_t* table;
    uint32_t* words;
};

uint32_t __stdcall find(Interface* self, uint32_t start, uint32_t tag)
{
    auto* w = self->words;
    ++w[5];
    w[6] = start;
    w[7] = tag;
    return w[1];
}

uint32_t __stdcall query(Interface* self, uint32_t index, uint32_t selector, uint32_t** out)
{
    auto* w = self->words;
    ++w[8];
    w[9] = index;
    w[10] = selector;
    if (w[2]) {
        *out = w + 3;
    }
    return w[4];
}

uint32_t __stdcall state(Interface* self, uint32_t index)
{
    auto* w = self->words;
    ++w[8];
    w[9] = index;
    w[10] = 0x14;
    return w[3];
}

// iron3d.dll 0x773a0. PUSH ECX initializes the out pointer to the unit.
Status gate(void* entry, uint32_t rva, BYTE* packet, uint16_t& control, uint32_t& value)
{
    uint32_t words[11];
    std::memcpy(words, packet, sizeof(words));
    uintptr_t table[10] = {};
    table[9] = reinterpret_cast<uintptr_t>(&find);
    table[5] = reinterpret_cast<uintptr_t>(&state);
    table[3] = reinterpret_cast<uintptr_t>(&query);
    Interface iface{table, words};
    const Interface original = iface;
    uint32_t unit[25] = {words[0]};
    unit[24] = reinterpret_cast<uint32_t>(&iface);
    uint32_t before[25];
    std::memcpy(before, unit, sizeof(unit));
    const auto eax = reinterpret_cast<uint32_t (__thiscall *)(void*)>(entry)(unit);
    control = readControlWord();
    const auto source = rva == 0x773a0
        ? (words[1] ? reinterpret_cast<uint32_t>(words[2] ? words + 3 : unit) : 0)
        : (words[1] == UINT32_MAX ? words[1] : words[3]);
    if ((eax & ~0xffu) != (source & ~0xffu) || std::memcmp(before, unit, sizeof(unit))
        || std::memcmp(&original, &iface, sizeof(iface))) {
        return Status::invalidMemory;
    }
    value = eax & 0xff;
    std::memcpy(packet, words, sizeof(words));
    return Status::success;
}

uint32_t __fastcall property(Interface* self, uint32_t index, uint32_t selector, uint32_t* out)
{
    auto* w = self->words;
    ++w[3];
    w[4] = index;
    w[5] = selector;
    *out = w[1];
    return w[2];
}

// iron3d.dll 0x7eda0 reads a pointer from Control slot +0x14.
uint32_t __stdcall ratio(Interface* self, uint32_t selector, uint32_t** out)
{
    ++self->words[1];
    self->words[2] = selector;
    *out = self->words;
    return 1;
}

Status invoke(void* entry, BYTE* memory, BYTE* packet, uint32_t length,
    uint16_t& control, uint32_t& value)
{
    const uint32_t delta = reinterpret_cast<uint32_t>(entry) - reinterpret_cast<uint32_t>(memory);
    if (length == 12) {
        if (delta + 0xe4374 != 0x7eda0) {
            return Status::invalidEntry;
        }
        uint32_t words[3];
        std::memcpy(words, packet, sizeof(words));
        uintptr_t table[6] = {};
        table[5] = reinterpret_cast<uintptr_t>(&ratio);
        Interface properties{table, words};
        uint32_t unit[0x4c / 4] = {};
        unit[0x48 / 4] = reinterpret_cast<uint32_t>(&properties);
        uint32_t before[0x4c / 4];
        std::memcpy(before, unit, sizeof(unit));
        value = reinterpret_cast<uint32_t (__thiscall *)(void*)>(entry)(unit);
        control = readControlWord();
        if (std::memcmp(before, unit, sizeof(unit)) || properties.table != table
            || properties.words != words || table[5] != reinterpret_cast<uintptr_t>(&ratio)) {
            return Status::invalidMemory;
        }
        std::memcpy(packet, words, sizeof(words));
        return Status::success;
    }
    if (length == 44) {
        const uint32_t rva = delta + 0xe64d0;
        if (rva != 0x77260 && rva != 0x77290 && rva != 0x773a0) {
            return Status::invalidEntry;
        }
        return gate(entry, rva, packet, control, value);
    }
    uint32_t words[6];
    std::memcpy(words, packet, sizeof(words));
    uint32_t iface[0x5bc / 4] = {};
    if (delta + 0x48a30 == 0x2ed60) {
        uintptr_t table[7] = {};
        table[6] = reinterpret_cast<uintptr_t>(&property);
        Interface properties{table, words};
        iface[0x30 / 4] = reinterpret_cast<uint32_t>(&properties);
        uint32_t before[0x5bc / 4];
        std::memcpy(before, iface, sizeof(iface));
        using State = uint32_t (__stdcall *)(void*, uint32_t);
        value = reinterpret_cast<State>(entry)(iface, words[0]);
        control = readControlWord();
        if (std::memcmp(before, iface, sizeof(iface)) || properties.table != table
            || properties.words != words) {
            return Status::invalidMemory;
        }
        std::memcpy(packet, words, sizeof(words));
        return Status::success;
    }
    // Control.dll 0x2e580, selector 0x75 only. The real slot +0x10 calls 0x2b410.
    if (delta + 0x48a30 != 0x2e580) {
        return Status::invalidEntry;
    }
    uint32_t prop[0x5c0 / 4] = {};
    uint32_t pilot[0x4c / 4] = {};
    uint32_t descriptor[3] = {1, 0, words[3]};
    pilot[0x48 / 4] = reinterpret_cast<uint32_t>(descriptor);
    prop[0] = reinterpret_cast<uint32_t>(memory) - 0x48a30 + 0x3b4fc;
    prop[0x5bc / 4] = words[2] ? reinterpret_cast<uint32_t>(pilot) : 0;
    iface[0x30 / 4] = reinterpret_cast<uint32_t>(prop);
    iface[0x5b8 / 4] = words[1];
    uint32_t saved;
    std::memcpy(&saved, memory, 4);
    std::memcpy(memory, words + 5, 4);
    BYTE* out = nullptr;
    using Query = uint32_t (__stdcall *)(void*, uint32_t, uint32_t, BYTE**);
    value = reinterpret_cast<Query>(entry)(iface, words[0], 0x75, &out);
    control = readControlWord();
    std::memcpy(words + 5, memory, 4);
    std::memcpy(memory, &saved, 4);
    if (out && out != memory) {
        return Status::invalidMemory;
    }
    words[4] = out != nullptr;
    std::memcpy(packet, words, sizeof(words));
    return Status::success;
}

} // namespace commandLink
