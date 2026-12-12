namespace ngiDraw {

using Word = uint32_t;
constexpr Word entryRva = 0x75e0;
constexpr Word resultRva = 0x3a464;
constexpr Word deviceRva = 0x3a488;
constexpr Word memoryLength = deviceRva + sizeof(Word) - resultRva;
constexpr Word textureSlot = 0x68 / sizeof(Word);

struct Texture {
    Word vtable, unknown0[8], records, unknown1[2];
    int32_t selected;
    BYTE unknown2[0x5d - 0x34], sourcePresent, unknown3[2];
};
static_assert(sizeof(Texture) == 0x60 && offsetof(Texture, records) == 0x24 &&
    offsetof(Texture, selected) == 0x30 && offsetof(Texture, sourcePresent) == 0x5d);

struct Draw {
    Word slot, primitive, fvf, vertices, count, indices, indexCount, flags;
};

struct Packet {
    Word hasDevice, primitive, flags, count, indexCount, setReply, drawReply, hresult;
    Word stateCalls, states[3][2];
    Draw draw;
    Word guard[9], status, tags, st[20], guard2[42];
    Texture texture;
    Word records[4][8], vertices[4][8];
    uint16_t indices[16];
    Word renderer[212];
};
static_assert(sizeof(Packet) == 404 * sizeof(Word) && offsetof(Packet, draw) == 15 * sizeof(Word) &&
    offsetof(Packet, status) == 32 * sizeof(Word) && offsetof(Packet, texture) == 96 * sizeof(Word) &&
    offsetof(Packet, records) == 120 * sizeof(Word) && offsetof(Packet, vertices) == 152 * sizeof(Word) &&
    offsetof(Packet, indices) == 184 * sizeof(Word) && offsetof(Packet, renderer) == 192 * sizeof(Word));

thread_local Packet* active;

Word __stdcall setRenderState(void*, Word state, Word value)
{
    const auto index = active->stateCalls++;
    if (index < _countof(active->states)) {
        active->states[index][0] = state;
        active->states[index][1] = value;
    }
    return active->setReply;
}

Word offset(const void* address)
{
    return reinterpret_cast<Word>(address) - reinterpret_cast<Word>(active);
}

Word __stdcall drawPrimitive(void*, Word primitive, Word fvf, void* vertices, Word count, Word flags)
{
    active->draw = {0x64, primitive, fvf, offset(vertices), count, 0, 0, flags};
    return active->drawReply;
}

Word __stdcall drawIndexedPrimitive(void*, Word primitive, Word fvf, void* vertices, Word count,
    uint16_t* indices, Word indexCount, Word flags)
{
    active->draw = {0x68, primitive, fvf, offset(vertices), count, offset(indices), indexCount, flags};
    return active->drawReply;
}

bool valid(const Packet& p)
{
    if (p.hasDevice > 1 || static_cast<int32_t>(p.count) > 4 || p.stateCalls || p.tags != 0xffff ||
        p.texture.vtable || (p.renderer[textureSlot] && p.renderer[textureSlot] != offsetof(Packet, texture))) {
        return false;
    }
    // The native UV pointer is records + 0x30 + selected * 32. The biased
    // address 0x10 with selected -2 yields exactly null without a memory read.
    if (p.texture.selected == -2) return p.texture.records == 0x10;
    return p.texture.records == offsetof(Packet, records) &&
        p.texture.selected >= -1 && p.texture.selected <= 2;
}

Word draw(void* entry, Packet& p)
{
    FLOATING_SAVE_AREA fp = {};
    fp.ControlWord = 0x007f;
    fp.StatusWord = p.status & 0xffff;
    fp.TagWord = p.tags;
    std::memcpy(fp.RegisterArea, p.st, sizeof(p.st));
    using Original = Word (__stdcall*)(Word*, Word, Word, void*, Word, uint16_t*, Word);
    __asm frstor fp
    const auto eax = reinterpret_cast<Original>(entry)(
        p.renderer, p.primitive, p.flags, p.vertices, p.count, p.indices, p.indexCount);
    __asm {
        fnsave fp
        fldcw word ptr fp
    }
    p.status = fp.StatusWord & 0xffff;
    p.tags = fp.TagWord & 0xffff;
    std::memcpy(p.st, fp.RegisterArea, sizeof(p.st));
    return eax;
}

Status invoke(void* entry, BYTE* memory, BYTE* packet, Word& value)
{
    auto* base = memory - resultRva;
    if (entry != base + entryRva) return Status::invalidEntry;
    Packet p;
    std::memcpy(&p, packet, sizeof(p));
    if (!valid(p)) return Status::invalidPacket;

    Word textureVtable[14] = {};
    textureVtable[0x34 / sizeof(Word)] = reinterpret_cast<Word>(base + 0x101c0);
    Word deviceVtable[27] = {};
    deviceVtable[0x50 / sizeof(Word)] = reinterpret_cast<Word>(&setRenderState);
    deviceVtable[0x64 / sizeof(Word)] = reinterpret_cast<Word>(&drawPrimitive);
    deviceVtable[0x68 / sizeof(Word)] = reinterpret_cast<Word>(&drawIndexedPrimitive);
    const Word device = reinterpret_cast<Word>(deviceVtable);

    auto& hresult = *reinterpret_cast<Word*>(memory);
    auto& currentDevice = *reinterpret_cast<Word*>(base + deviceRva);
    const auto savedHresult = hresult, savedDevice = currentDevice;
    auto* savedActive = active;
    auto& rendererTexture = p.renderer[textureSlot];
    const auto textureOffset = rendererTexture, recordsOffset = p.texture.records;
    __try {
        active = &p;
        hresult = p.hresult;
        currentDevice = p.hasDevice ? reinterpret_cast<Word>(&device) : 0;
        if (textureOffset) {
            rendererTexture = reinterpret_cast<Word>(&p.texture);
            p.texture.vtable = reinterpret_cast<Word>(textureVtable);
            if (recordsOffset == offsetof(Packet, records)) p.texture.records = reinterpret_cast<Word>(p.records);
        }
        value = draw(entry, p);
        p.hresult = hresult;
    } __finally {
        rendererTexture = textureOffset;
        p.texture.records = recordsOffset;
        p.texture.vtable = 0;
        hresult = savedHresult;
        currentDevice = savedDevice;
        active = savedActive;
    }
    std::memcpy(packet, &p, sizeof(p));
    return p.stateCalls <= _countof(p.states) ? Status::success : Status::invalidPacket;
}

} // namespace ngiDraw
