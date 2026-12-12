// Ngi32.dll NRes vtable at 0x318bc. Four argument words, a 36-byte
// query, then the exact bytes of a memory-backed archive.
namespace nres {

uint32_t word(const BYTE* data)
{
    uint32_t value;
    std::memcpy(&value, data, sizeof(value));
    return value;
}

Status invoke(void* entry, BYTE* table, BYTE* packet, uint32_t length,
    uint16_t& control, uint32_t& value)
{
    auto* base = packet + 52;
    const auto size = length - 52;
    const auto count = word(base + 8);
    const auto address = reinterpret_cast<uint32_t>(entry);
    const auto rva = address - reinterpret_cast<uint32_t>(table) + 0x318bc;
    // Mode 2 replaces the data region with one result word per row.
    // Only these two search methods are independent of the data region.
    const bool batch = word(packet + 12) == 2;
    if (batch && ((rva != 0x11e60 && rva != 0x11f20) || size != 16 + 68ull * count)) {
        return Status::invalidPacket;
    }
    if (word(base) != 0x7365524e || word(base + 4) != 0x100 || word(base + 12) != size
        || count > (size - 16) / 64 || !std::memchr(packet + 16, 0, 36)) {
        return Status::invalidPacket;
    }
    const auto offset = size - count * 64;
    for (uint32_t i = 0; i < count; ++i) {
        const auto* row = base + offset + 64 * i;
        const auto start = word(row + 56);
        if ((!batch && (start < 16 || start > offset || word(row + 12) > offset - start))
            || word(row + 60) >= count || !std::memchr(row + 20, 0, 36)) {
            return Status::invalidPacket;
        }
    }
    const auto arg = word(packet);
    if (rva == 0x197d0) {
        if (arg > offset - 16) {
            return Status::invalidPacket;
        }
        value = reinterpret_cast<uint32_t (__fastcall *)(BYTE*, uint32_t)>(entry)(base + 16, arg);
        control = readControlWord();
        return Status::success;
    }

    uint32_t self[0x68 / 4] = {};
    self[0] = reinterpret_cast<uint32_t>(table);
    self[1] = count;
    self[2] = reinterpret_cast<uint32_t>(base);
    self[3] = self[2] + offset;
    self[0x64 / 4] = packet[8];
    uint32_t before[0x68 / 4];
    std::memcpy(before, self, sizeof(self));
    using Get = uint32_t (__stdcall *)(void*);
    using Find = uint32_t (__stdcall *)(void*, uint32_t);
    using Data = uint32_t (__stdcall *)(void*, uint32_t, uint32_t);
    if (batch && word(table + (rva == 0x11e60 ? 0x0c : 0x20)) == address) {
        value = 0;
        for (uint32_t i = 0; i < count; ++i) {
            const auto* row = base + offset + 64 * i;
            const auto key = rva == 0x11e60 ? reinterpret_cast<uint32_t>(row + 20) : word(row);
            value = reinterpret_cast<Find>(entry)(self, key);
            std::memcpy(base + 16 + 4 * i, &value, 4);
        }
    } else if (rva == 0x19df0 && word(table + 8) == address) {
        value = reinterpret_cast<Get>(entry)(self);
    } else if (rva == 0xdf80 && word(table + 0x14) == address) {
        value = reinterpret_cast<Get>(entry)(self) - before[2];
    } else if (rva == 0x11e60 && word(table + 0x0c) == address) {
        const auto name = word(packet + 12) ? reinterpret_cast<uint32_t>(packet + 16) : 0;
        value = reinterpret_cast<Find>(entry)(self, name);
    } else if ((rva == 0x11f20 && word(table + 0x20) == address)
        || (rva == 0x11f50 && word(table + 0x10) == address)) {
        value = reinterpret_cast<Find>(entry)(self, arg);
    } else if ((rva == 0x11f80 && word(table + 0x18) == address)
        || (rva == 0x11fc0 && word(table + 0x24) == address)) {
        const auto result = reinterpret_cast<Data>(entry)(self, arg, word(packet + 4));
        value = result ? result - before[2] : 0;
    } else {
        return Status::invalidEntry;
    }
    control = readControlWord();
    return std::memcmp(before, self, sizeof(self)) ? Status::invalidMemory : Status::success;
}

} // namespace nres
