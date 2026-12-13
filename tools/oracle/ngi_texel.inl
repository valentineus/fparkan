// Ngi32.dll texel converters, reached only through the texture-format table at
// .data 0x34478: nine 0x44-byte entries, word +0x1c a palette converter
// (fastcall ECX, result in EAX, RET) and word +0x20 a row converter (fastcall
// ECX = destination texels, EDX = source pixels, two stack words, RET 8). The
// memory RVA is the table; the entry must be one of its words, and the slot it
// sits in selects the calling convention.
//
// Packet, little-endian:
//   word 0       rva     converter RVA, must equal the entry
//   word 1       color   palette: ECX (PALETTEENTRY as a dword); rows: 0
//   word 2       bytes   rows: first stack word, source length in bytes; palette: 0
//   word 3       repeat  rows: second stack word (signed); palette: 0
//   word 4       eax     out: EAX of a palette converter; rows: in and out 0
//   words 5..36  src     32 source pixels; rows: EDX points at src[0]
//   words 37..100 dst    128 16-bit texels; rows: ECX points at dst[0], in/out
namespace ngiTexel {

using Word = uint32_t;
constexpr Word tableRva = 0x34478;
constexpr Word entrySize = 0x44;
constexpr Word entryCount = 9;
constexpr Word memoryLength = entryCount * entrySize;
constexpr Word paletteSlot = 0x1c;
constexpr Word rowSlot = 0x20;

struct Packet {
    Word rva, color, bytes, repeat, eax;
    Word src[32];
    uint16_t dst[128];
};
static_assert(sizeof(Packet) == 404);

// Offset within its table entry of the word that holds `entry`, or 0.
Word slotOf(const BYTE* memory, void* entry)
{
    const Word slots[] = {paletteSlot, rowSlot};
    for (Word k = 0; k < entryCount; ++k) {
        for (Word i = 0; i < _countof(slots); ++i) {
            Word word;
            std::memcpy(&word, memory + k * entrySize + slots[i], sizeof(word));
            if (word == reinterpret_cast<Word>(entry)) return slots[i];
        }
    }
    return 0;
}

// Every source read and texel write stays inside the packet arrays.
bool validRows(const Packet& p)
{
    const uint64_t n = p.bytes >> 2;
    if (p.color || p.eax || n > _countof(p.src)) return false;
    const auto repeat = static_cast<int32_t>(p.repeat);
    return repeat < 0 || n * (static_cast<uint64_t>(repeat) + 1) <= _countof(p.dst);
}

Status invoke(void* entry, BYTE* memory, BYTE* packet, Word& value)
{
    Packet p;
    std::memcpy(&p, packet, sizeof(p));
    const auto base = reinterpret_cast<Word>(memory) - tableRva;
    if (reinterpret_cast<Word>(entry) - base != p.rva) return Status::invalidPacket;
    const Word slot = slotOf(memory, entry);
    if (slot == paletteSlot) {
        if (p.bytes || p.repeat || p.eax) return Status::invalidPacket;
        const Word color = p.color;
        Word result;
        __asm {
            mov ecx, color
            call entry
            mov result, eax
        }
        p.eax = result;
        value = result;
    } else if (slot == rowSlot) {
        if (!validRows(p)) return Status::invalidPacket;
        Word* src = p.src;
        uint16_t* dst = p.dst;
        const Word bytes = p.bytes, repeat = p.repeat;
        Word moved;
        __asm {
            mov esi, esp
            push repeat
            push bytes
            mov ecx, dst
            mov edx, src
            call entry
            mov edx, esp
            mov esp, esi
            sub edx, esi
            mov moved, edx
        }
        if (moved) return Status::invalidEntry;
        value = 0;
    } else {
        return Status::invalidEntry;
    }
    std::memcpy(packet, &p, sizeof(p));
    return Status::success;
}

} // namespace ngiTexel
