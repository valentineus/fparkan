// Ngi32.dll RVA 0x1b22e. Keep the window, tables and three scratch words.
namespace lzss {
constexpr uint32_t stateBytes = 0x3e0a8 - 0x3a910;
struct Header { uint32_t flags, size, packed; };

bool valid(const BYTE* packet, uint32_t length)
{
    if (length < sizeof(Header)) return false;
    Header h;
    std::memcpy(&h, packet, sizeof(h));
    // A final adaptive match writes up to 60 bytes. Simple matches read
    // a 16-bit word when only its low byte remains in the supplied stream.
    return sizeof(Header) + stateBytes + uint64_t(h.size) + 64 + h.packed + 1 == length;
}

uint32_t invoke(void* entry, BYTE* memory, BYTE* packet, uint16_t& control)
{
    using Entry = uint32_t (__stdcall *)(uint32_t, uint32_t, BYTE*, uint32_t, BYTE*, uint32_t);
    Header h;
    std::memcpy(&h, packet, sizeof(h));
    BYTE before[stateBytes];
    BYTE* state = packet + sizeof(h);
    BYTE* dst = state + stateBytes;
    BYTE* src = dst + h.size + 64;
    std::memcpy(before, memory, stateBytes);
    std::memcpy(memory, state, stateBytes);
    auto eax = reinterpret_cast<Entry>(entry)(h.flags, 0, dst, h.size, src, h.packed);
    control = readControlWord();
    std::memcpy(state, memory, stateBytes);
    std::memcpy(memory, before, stateBytes);
    uint32_t end;
    std::memcpy(&end, state + stateBytes - 12, sizeof(end));
    end -= reinterpret_cast<uint32_t>(dst);
    std::memcpy(state + stateBytes - 12, &end, sizeof(end));
    // Simple LZSS overwrites AX only. Check that the high half still
    // belongs to the end pointer, independently of the packet's address.
    if (!(h.flags & 0x80)) eax ^= reinterpret_cast<uint32_t>(dst + h.size) & 0xffff0000u;
    return eax;
}
} // namespace lzss
