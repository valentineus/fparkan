namespace ngiDraw {

using Word = uint32_t;
constexpr Word entryRva = 0x75e0;
constexpr Word bindTextureRva = 0x8bf0;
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

Status invokeState(void* entry, BYTE* memory, BYTE* packet, Word& value);
Status invokeBindTexture(void* entry, BYTE* memory, BYTE* packet, Word& value);

Status invoke(void* entry, BYTE* memory, BYTE* packet, Word& value)
{
    auto* base = memory - resultRva;
    if (entry == base + bindTextureRva) return invokeBindTexture(entry, memory, packet, value);
    if (entry != base + entryRva) return invokeState(entry, memory, packet, value);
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

constexpr Word modeRva = 0x8680;
constexpr Word getStateRva = 0x86e0;
constexpr Word setStateRva = 0x8700;

struct StateChange {
    Word state, value, cached;
};

struct StatePacket {
    Word hasDevice, state, value, output, reply, hresult, count;
    StateChange changes[5];
    Word initialEax, canary[114], renderer[267];
};
static_assert(sizeof(StatePacket) == sizeof(Packet) && offsetof(StatePacket, hasDevice) == 0 &&
    offsetof(StatePacket, state) == sizeof(Word) && offsetof(StatePacket, value) == 2 * sizeof(Word) &&
    offsetof(StatePacket, output) == 3 * sizeof(Word) && offsetof(StatePacket, reply) == 4 * sizeof(Word) &&
    offsetof(StatePacket, hresult) == 5 * sizeof(Word) && offsetof(StatePacket, count) == 6 * sizeof(Word) &&
    offsetof(StatePacket, changes) == 7 * sizeof(Word) && offsetof(StatePacket, initialEax) == 22 * sizeof(Word) &&
    offsetof(StatePacket, canary) == 23 * sizeof(Word) && offsetof(StatePacket, renderer) == 137 * sizeof(Word));

struct StateDevice {
    Word* vtable;
    StatePacket* packet;
    bool invalidCallback;
};

Word __stdcall recordState(StateDevice* device, Word state, Word value)
{
    auto& p = *device->packet;
    const auto index = p.count++;
    const auto signedState = static_cast<int32_t>(state);
    if (index < _countof(p.changes) && signedState >= -71 && signedState <= 156) {
        p.changes[index] = {state, value, p.renderer[71 + signedState]};
    } else {
        device->invalidCallback = true;
    }
    return p.reply;
}

bool validState(Word rva, const StatePacket& p)
{
    if (p.hasDevice > 1 || p.count) return false;
    const auto state = static_cast<int32_t>(p.state);
    if (rva == modeRva) {
        // Include the row preceding mode zero and check the wrapped table address.
        return p.hasDevice == 1 && p.state * 40u + 40u <= 7u * 40u;
    }
    if (rva == getStateRva) {
        // The signed guard precedes a 32-bit, wrapping cache offset.
        return state >= 156 || 0x11cu + p.state * 4u < sizeof(p.renderer);
    }
    return state >= -71 && state <= 156;
}

__declspec(noinline) Word callSetState(void* entry, Word* renderer, Word state, Word value, Word initial)
{
    Word result;
    __asm {
        push value
        push state
        push renderer
        mov eax, initial
        call entry
        mov result, eax
    }
    return result;
}

Status invokeState(void* entry, BYTE* memory, BYTE* packet, Word& value)
{
    auto* base = memory - resultRva;
    const auto rva = reinterpret_cast<Word>(entry) - reinterpret_cast<Word>(base);
    if (rva != modeRva && rva != getStateRva && rva != setStateRva) return Status::invalidEntry;

    StatePacket p;
    std::memcpy(&p, packet, sizeof(p));
    if (!validState(rva, p)) return Status::invalidPacket;

    Word deviceVtable[0x50 / sizeof(Word) + 1] = {};
    deviceVtable[0x50 / sizeof(Word)] = reinterpret_cast<Word>(&recordState);
    StateDevice device = {deviceVtable, &p, false};
    auto& hresult = *reinterpret_cast<Word*>(memory);
    auto& currentDevice = *reinterpret_cast<Word*>(base + deviceRva);
    const auto savedHresult = hresult, savedDevice = currentDevice;
    __try {
        hresult = p.hresult;
        currentDevice = p.hasDevice ? reinterpret_cast<Word>(&device) : 0;
        if (rva == modeRva) {
            using Original = Word (__fastcall*)(Word*, Word);
            value = reinterpret_cast<Original>(entry)(p.renderer, p.state);
        } else if (rva == getStateRva) {
            using Original = Word (__stdcall*)(Word*, Word, Word*);
            value = reinterpret_cast<Original>(entry)(p.renderer, p.state, &p.output);
        } else {
            value = callSetState(entry, p.renderer, p.state, p.value, p.initialEax);
        }
        p.hresult = hresult;
    } __finally {
        hresult = savedHresult;
        currentDevice = savedDevice;
    }

    if (device.invalidCallback) return Status::invalidPacket;
    if (rva == getStateRva && static_cast<int32_t>(p.state) < 156) {
        if (value != reinterpret_cast<Word>(&p.output)) return Status::invalidPacket;
        value = offsetof(StatePacket, output);
    }
    std::memcpy(packet, &p, sizeof(p));
    return Status::success;
}

constexpr Word textureStageCount = 4;
constexpr Word invalidTextureHandle = ~Word{0};

struct BindTexture {
    Word vtable, refs, unknown0[11], surface, unknown1[10];
};
static_assert(sizeof(BindTexture) == 24 * sizeof(Word) &&
    offsetof(BindTexture, vtable) == 0 && offsetof(BindTexture, refs) == sizeof(Word) &&
    offsetof(BindTexture, surface) == 13 * sizeof(Word));

struct BindEvent {
    Word tag, arg0, arg1, slot;
};
static_assert(sizeof(BindEvent) == 4 * sizeof(Word));

struct BindPacket {
    Word stage, incoming, initialEax, hresult, reply, eventCount;
    BindEvent events[2];
    Word canary[75];
    BindTexture textures[2];
    Word renderer[267];
};
static_assert(sizeof(BindPacket) == sizeof(Packet) &&
    offsetof(BindPacket, stage) == 0 && offsetof(BindPacket, incoming) == sizeof(Word) &&
    offsetof(BindPacket, initialEax) == 2 * sizeof(Word) && offsetof(BindPacket, hresult) == 3 * sizeof(Word) &&
    offsetof(BindPacket, reply) == 4 * sizeof(Word) && offsetof(BindPacket, eventCount) == 5 * sizeof(Word) &&
    offsetof(BindPacket, events) == 6 * sizeof(Word) && offsetof(BindPacket, canary) == 14 * sizeof(Word) &&
    offsetof(BindPacket, textures) == 89 * sizeof(Word) && offsetof(BindPacket, renderer) == 137 * sizeof(Word));

struct BindDevice {
    Word* vtable;
    BindPacket* packet;
    bool invalidCallback;
};

thread_local BindDevice* activeBind;

template<class TexturePacket> Word bindPointer(const TexturePacket& p, Word handle)
{
    return handle ? reinterpret_cast<Word>(&p.textures[handle - 1]) : 0;
}

template<class TexturePacket> Word bindHandle(const TexturePacket& p, Word pointer)
{
    if (!pointer) return 0;
    if (pointer == bindPointer(p, 1)) return 1;
    if (pointer == bindPointer(p, 2)) return 2;
    return invalidTextureHandle;
}

void recordBindEvent(Word tag, Word arg0, Word arg1)
{
    auto& p = *activeBind->packet;
    const auto index = p.eventCount++;
    const auto slot = bindHandle(p, p.renderer[textureSlot + p.stage]);
    if (index >= _countof(p.events) || slot == invalidTextureHandle) {
        activeBind->invalidCallback = true;
        return;
    }
    p.events[index] = {tag, arg0, arg1, slot};
}

Word __fastcall destroyBoundTexture(BindTexture* self, void*, Word flag)
{
    const auto handle = bindHandle(*activeBind->packet, reinterpret_cast<Word>(self));
    if (!handle || handle == invalidTextureHandle) activeBind->invalidCallback = true;
    recordBindEvent(0x38, handle, flag);
    return 0x2323;
}

Word __stdcall setDeviceTexture(void* self, Word stage, Word surface)
{
    if (self != activeBind) activeBind->invalidCallback = true;
    recordBindEvent(0x8c, stage, surface);
    return activeBind->packet->reply;
}

__declspec(noinline) Word callBindTexture(void* entry, Word* renderer, Word nativeTexture, Word stage, Word initialEax)
{
    Word result;
    __asm {
        push stage
        push nativeTexture
        mov ecx, renderer
        mov eax, initialEax
        call entry
        mov result, eax
    }
    return result;
}

Status invokeBindTexture(void* entry, BYTE* memory, BYTE* packet, Word& value)
{
    BindPacket p;
    std::memcpy(&p, packet, sizeof(p));
    if (p.stage >= textureStageCount || p.incoming > _countof(p.textures) || p.eventCount ||
        p.textures[0].vtable || p.textures[1].vtable) {
        return Status::invalidPacket;
    }
    auto& slot = p.renderer[textureSlot + p.stage];
    if (slot > _countof(p.textures)) return Status::invalidPacket;

    auto* base = memory - resultRva;
    Word textureVtable[0x38 / sizeof(Word) + 1] = {};
    textureVtable[0x04 / sizeof(Word)] = reinterpret_cast<Word>(base + 0x10120);
    textureVtable[0x08 / sizeof(Word)] = reinterpret_cast<Word>(base + 0x10180);
    textureVtable[0x38 / sizeof(Word)] = reinterpret_cast<Word>(&destroyBoundTexture);
    Word deviceVtable[0x8c / sizeof(Word) + 1] = {};
    deviceVtable[0x8c / sizeof(Word)] = reinterpret_cast<Word>(&setDeviceTexture);
    BindDevice device = {deviceVtable, &p, false};

    auto& hresult = *reinterpret_cast<Word*>(memory);
    auto& currentDevice = *reinterpret_cast<Word*>(base + deviceRva);
    const auto savedHresult = hresult, savedDevice = currentDevice;
    auto* savedActive = activeBind;
    const auto vtable = reinterpret_cast<Word>(textureVtable);
    const auto incoming = bindPointer(p, p.incoming);
    __try {
        activeBind = &device;
        hresult = p.hresult;
        currentDevice = reinterpret_cast<Word>(&device);
        p.textures[0].vtable = vtable;
        p.textures[1].vtable = vtable;
        slot = bindPointer(p, slot);
        value = callBindTexture(entry, p.renderer, incoming, p.stage, p.initialEax);
        p.hresult = hresult;
        if (p.textures[0].vtable != vtable || p.textures[1].vtable != vtable) device.invalidCallback = true;
    } __finally {
        p.textures[0].vtable = 0;
        p.textures[1].vtable = 0;
        hresult = savedHresult;
        currentDevice = savedDevice;
        activeBind = savedActive;
    }

    slot = bindHandle(p, slot);
    if (device.invalidCallback || p.eventCount > _countof(p.events) || slot == invalidTextureHandle) {
        return Status::invalidPacket;
    }
    std::memcpy(packet, &p, sizeof(p));
    return Status::success;
}

} // namespace ngiDraw
