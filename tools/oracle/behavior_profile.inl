namespace behaviorProfile {
struct Object {
    uintptr_t* table;
    BYTE* packet;
    BYTE padding[0xafc - 8];
    uint32_t flags;
};

uint32_t __stdcall load(Object* self, uint32_t mode, const char* archive, const char* name)
{
    BYTE* p = self->packet;
    ++p[8];
    std::memcpy(p + 12, &mode, 4);
    std::memcpy(p + 16, archive, strnlen(archive, 11) + 1);
    std::memcpy(p + 28, name, strnlen(name, 19) + 1);
    uint32_t reply;
    std::memcpy(&reply, p + 4, 4);
    return reply;
}

Status select(void* entry, BYTE* packet, uint16_t& control, uint32_t& value)
{
    uintptr_t table[26] = {};
    table[25] = reinterpret_cast<uintptr_t>(&load);
    Object object{table, packet, {}, 0};
    std::memcpy(&object.flags, packet, 4);
    const Object before = object;
    value = reinterpret_cast<uint32_t (__thiscall *)(Object*)>(entry)(&object);
    control = readControlWord();
    return std::memcmp(&before, &object, sizeof(object)) ? Status::invalidMemory : Status::success;
}

struct Binder {
    uintptr_t* table;
    BYTE* packet;
    uint32_t count;
};

// ECX is the binder. EDX is unused and the three arguments are on the stack.
uint32_t __fastcall bind(Binder* self, void*, const char* type, const char* name, BYTE* field)
{
    const uint32_t i = self->count++;
    if (i >= 27) {
        return 0;
    }
    BYTE* row = self->packet + 128 + 36 * i;
    const uint32_t offset = reinterpret_cast<uint32_t>(field) - reinterpret_cast<uint32_t>(self->packet);
    std::memcpy(row, &offset, 4);
    std::memcpy(row + 4, type, strnlen(type, 7) + 1);
    std::memcpy(row + 12, name, strnlen(name, 23) + 1);
    return 0x31415900u + i;
}

Status invoke(void* entry, BYTE* memory, BYTE* packet, uint32_t length, uint16_t& control, uint32_t& value)
{
    if (!memory && length == 48) {
        return select(entry, packet, control, value);
    }
    const uint32_t base = reinterpret_cast<uint32_t>(memory) - 0x591b0;
    const uint32_t rva = reinterpret_cast<uint32_t>(entry) - base;
    if (rva == 0x22d90 && length == 128) {
        auto* result = reinterpret_cast<BYTE* (__thiscall *)(BYTE*)>(entry)(packet);
        control = readControlWord();
        if (result != packet) {
            return Status::invalidMemory;
        }
        value = 0; // EAX relative to this
        uint32_t table;
        std::memcpy(&table, packet + 0x6c, 4);
        table -= base;
        std::memcpy(packet + 0x6c, &table, 4);
        return Status::success;
    }
    if (rva == 0x22e20 && length == 128 + 27 * 36) {
        uintptr_t table[9] = {};
        table[8] = reinterpret_cast<uintptr_t>(&bind);
        Binder binder{table, packet, 0};
        value = reinterpret_cast<uint32_t (__thiscall *)(BYTE*, Binder*)>(entry)(packet, &binder);
        control = readControlWord();
        return binder.count == 27 ? Status::success : Status::invalidMemory;
    }
    control = readControlWord();
    return Status::invalidPacket;
}
} // namespace behaviorProfile
