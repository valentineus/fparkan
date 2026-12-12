namespace variation {
struct Packet {
    uint32_t table, tree, unused[2], random, scale, reserved;
    int32_t previous;
    uint32_t bank, size, key;
    int32_t count;
};
static_assert(sizeof(Packet) == 48);

// A constant stream can keep 0x8eb10 in its retry loop forever. Only run
// inputs with a known exit. This check never supplies the oracle result.
bool canRun(const Packet& p)
{
    if (p.count < -2 || p.count > 8) return false;
    if (p.count <= 1 || p.previous < 0 || p.previous >= p.count) return true;
    uint16_t a = static_cast<uint16_t>(p.random);
    uint16_t b = static_cast<uint16_t>(p.random >> 16);
    for (int i = 0; i < 64; ++i) {
        a = static_cast<uint16_t>((a << 1) ^ b);
        b = static_cast<uint16_t>((b >> 1) ^ a);
        if (b % p.count != p.previous) return true;
    }
    return false;
}

// The first word of each 12-byte string is returned verbatim, never dereferenced.
struct Tree {
    uint32_t head[8], node[8], strings[9][3];
};

void prepare(Tree& t, const Packet& p)
{
    if (p.count == -1) return;
    t.head[1] = reinterpret_cast<uint32_t>(t.node);
    t.node[4] = p.key;
    t.node[5] = reinterpret_cast<uint32_t>(&t.strings[1]);
    t.node[6] = reinterpret_cast<uint32_t>(&t.strings[p.count == -2 ? 0 : 1 + p.count]);
    t.node[7] = reinterpret_cast<uint32_t>(t.strings + 9);
    for (int i = 1; i <= 8; ++i) t.strings[i][0] = 0x51000000 + 0x100 * (i - 1);
}

// iron3d.dll, GOG. Use the size selector's own vtable, including the real
// getter at RVA 0x626a0. Only the two process-local pointers are normalized.
Status invoke(void* entry, BYTE* memory, BYTE* bytes, uint16_t& control, uint32_t& value)
{
    const auto base = reinterpret_cast<uintptr_t>(memory) - 0xe6164;
    const auto rva = reinterpret_cast<uintptr_t>(entry) - base;
    uintptr_t getter;
    std::memcpy(&getter, memory + 4, sizeof(getter));
    if ((rva != 0x8eb10 && rva != 0x8ecc0) || getter != base + 0x626a0) return Status::invalidEntry;
    Packet p;
    std::memcpy(&p, bytes, sizeof(p));
    if (!canRun(p)) return Status::invalidPacket;
    Tree tree{};
    prepare(tree, p);
    const Tree before = tree;
    p.table = reinterpret_cast<uint32_t>(memory);
    p.tree = reinterpret_cast<uint32_t>(tree.head);
    using Choose = uint32_t (__thiscall *)(Packet*);
    using SelectSize = uint32_t (__thiscall *)(Packet*, uint32_t);
    value = rva == 0x8eb10 ? reinterpret_cast<Choose>(entry)(&p)
                           : reinterpret_cast<SelectSize>(entry)(&p, p.size);
    control = readControlWord();
    if (p.table != reinterpret_cast<uint32_t>(memory)
        || p.tree != reinterpret_cast<uint32_t>(tree.head)
        || std::memcmp(&tree, &before, sizeof(tree)) != 0) return Status::invalidMemory;
    std::memcpy(bytes + 8, reinterpret_cast<const BYTE*>(&p) + 8, sizeof(p) - 8);
    return Status::success;
}
} // namespace variation
