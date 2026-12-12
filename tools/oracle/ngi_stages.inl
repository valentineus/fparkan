namespace ngiDraw {

constexpr Word stagesRva = 0x8750;
constexpr Word stageDescriptorSlot = 32;
constexpr Word stageStateCache = 266;
constexpr Word stageStateCount = 25;

struct StageRecord {
    Word stage, key, value;
};

struct StagesPacket {
    Word hasDevice, mode, first, second, hresult, stageReply, bindReply, blockReply;
    Word bump[8], eventCount;
    BindEvent events[15];
    Word guard[3];
    BindTexture textures[2];
    Word renderer[466], descriptor[11];
    StageRecord records[74];
    Word tail[69];
};
static_assert(sizeof(StageRecord) == 3 * sizeof(Word) && sizeof(StagesPacket) == 896 * sizeof(Word) &&
    offsetof(StagesPacket, bump) == 8 * sizeof(Word) && offsetof(StagesPacket, eventCount) == 16 * sizeof(Word) &&
    offsetof(StagesPacket, events) == 17 * sizeof(Word) && offsetof(StagesPacket, guard) == 77 * sizeof(Word) &&
    offsetof(StagesPacket, textures) == 80 * sizeof(Word) && offsetof(StagesPacket, renderer) == 128 * sizeof(Word) &&
    offsetof(StagesPacket, descriptor) == 594 * sizeof(Word) && offsetof(StagesPacket, records) == 605 * sizeof(Word) &&
    offsetof(StagesPacket, tail) == 827 * sizeof(Word));

struct StagesDevice {
    Word* vtable;
    StagesPacket* packet;
    Word* hresult;
    bool invalidCallback;
};

thread_local StagesDevice* activeStages;

void recordStagesEvent(BindEvent event)
{
    auto& p = *activeStages->packet;
    const auto index = p.eventCount++;
    if (index >= _countof(p.events)) {
        activeStages->invalidCallback = true;
        return;
    }
    p.events[index] = event;
}

Word __stdcall setStagesTexture(void* self, Word stage, Word surface)
{
    const auto& p = *activeStages->packet;
    const auto slot = stage < textureStageCount ? bindHandle(p, p.renderer[textureSlot + stage]) : invalidTextureHandle;
    if (self != activeStages || slot == invalidTextureHandle) activeStages->invalidCallback = true;
    recordStagesEvent({0x8c, stage, surface, slot});
    return p.bindReply;
}

Word __fastcall destroyStagesTexture(BindTexture* self, void*, Word flag)
{
    const auto handle = bindHandle(*activeStages->packet, reinterpret_cast<Word>(self));
    if (!handle || handle == invalidTextureHandle) activeStages->invalidCallback = true;
    recordStagesEvent({0x38, handle, flag, 0});
    return 0x2323;
}

Word __stdcall setTextureStageState(void* self, Word stage, Word key, Word value)
{
    const auto& p = *activeStages->packet;
    if (self != activeStages || stage != 0 || key >= stageStateCount || p.renderer[stageStateCache + key] != value) {
        activeStages->invalidCallback = true;
    }
    recordStagesEvent({0x94, stage, key, value});
    return p.stageReply;
}

Word __stdcall applyStateBlock(void* self, Word block)
{
    const auto& p = *activeStages->packet;
    if (self != activeStages) activeStages->invalidCallback = true;
    recordStagesEvent({0x9c, block, *activeStages->hresult, p.renderer[60]});
    return p.blockReply;
}

bool validStages(const StagesPacket& p, bool hasBumpMode, Word effectiveMode)
{
    if (p.hasDevice > 1 || p.mode > 13 || p.second > _countof(p.textures) || p.eventCount ||
        p.textures[0].vtable || p.textures[1].vtable ||
        p.renderer[stageDescriptorSlot + effectiveMode] != offsetof(StagesPacket, descriptor) ||
        p.descriptor[2] != offsetof(StagesPacket, records) || p.descriptor[3] > _countof(p.records)) {
        return false;
    }
    if (hasBumpMode ? (p.first && p.first != offsetof(StagesPacket, bump)) : p.first > _countof(p.textures)) {
        return false;
    }
    if (p.bump[0] > _countof(p.textures) || p.bump[1] > _countof(p.textures)) return false;
    for (Word i = 0; i < textureStageCount; ++i) {
        if (p.renderer[textureSlot + i] > _countof(p.textures) || p.descriptor[6 + i] >= textureStageCount) return false;
    }
    for (Word i = 0; i < p.descriptor[3]; ++i) {
        const auto& record = p.records[i];
        if (record.stage == ~Word{0} ? record.key >= 156 : record.stage >= 8 || record.key >= stageStateCount) {
            return false;
        }
    }
    return true;
}

Status invokeStages(void* entry, BYTE* memory, BYTE* packet, Word& value)
{
    StagesPacket p;
    std::memcpy(&p, packet, sizeof(p));
    const bool hasBumpMode = p.mode == 10 || p.mode == 11;
    const Word effectiveMode = p.first ? p.mode : 0;
    if (!validStages(p, hasBumpMode, effectiveMode)) return Status::invalidPacket;

    auto* base = memory - resultRva;
    Word textureVtable[0x38 / sizeof(Word) + 1] = {};
    textureVtable[0x04 / sizeof(Word)] = reinterpret_cast<Word>(base + 0x10120);
    textureVtable[0x08 / sizeof(Word)] = reinterpret_cast<Word>(base + 0x10180);
    textureVtable[0x38 / sizeof(Word)] = reinterpret_cast<Word>(&destroyStagesTexture);
    Word deviceVtable[0x9c / sizeof(Word) + 1] = {};
    deviceVtable[0x8c / sizeof(Word)] = reinterpret_cast<Word>(&setStagesTexture);
    deviceVtable[0x94 / sizeof(Word)] = reinterpret_cast<Word>(&setTextureStageState);
    deviceVtable[0x9c / sizeof(Word)] = reinterpret_cast<Word>(&applyStateBlock);

    auto& hresult = *reinterpret_cast<Word*>(memory);
    auto& currentDevice = *reinterpret_cast<Word*>(base + deviceRva);
    const auto savedHresult = hresult, savedDevice = currentDevice;
    auto* savedActive = activeStages;
    StagesDevice device = {deviceVtable, &p, &hresult, false};
    const auto vtable = reinterpret_cast<Word>(textureVtable);
    const auto nativeDescriptor = reinterpret_cast<Word>(p.descriptor);
    const auto nativeRecords = reinterpret_cast<Word>(p.records);
    const Word bumpHandles[] = {p.bump[0], p.bump[1]};
    const Word first = hasBumpMode ? (p.first ? reinterpret_cast<Word>(p.bump) : 0) : bindPointer(p, p.first);
    const Word second = bindPointer(p, p.second);
    auto& descriptorSlot = p.renderer[stageDescriptorSlot + effectiveMode];
    bool invalidPointer = false;
    __try {
        activeStages = &device;
        hresult = p.hresult;
        currentDevice = p.hasDevice ? reinterpret_cast<Word>(&device) : 0;
        for (auto& texture : p.textures) texture.vtable = vtable;
        for (Word i = 0; i < textureStageCount; ++i) {
            auto& slot = p.renderer[textureSlot + i];
            slot = bindPointer(p, slot);
        }
        for (Word i = 0; i < _countof(bumpHandles); ++i) p.bump[i] = bindPointer(p, bumpHandles[i]);
        descriptorSlot = nativeDescriptor;
        p.descriptor[2] = nativeRecords;

        using Original = Word (__fastcall*)(Word*, Word, Word, Word);
        value = reinterpret_cast<Original>(entry)(p.renderer, p.mode, first, second);
        p.hresult = hresult;
    } __finally {
        invalidPointer = descriptorSlot != nativeDescriptor || p.descriptor[2] != nativeRecords;
        descriptorSlot = offsetof(StagesPacket, descriptor);
        p.descriptor[2] = offsetof(StagesPacket, records);
        for (Word i = 0; i < _countof(bumpHandles); ++i) {
            if (p.bump[i] != bindPointer(p, bumpHandles[i])) invalidPointer = true;
            p.bump[i] = bumpHandles[i];
        }
        for (Word i = 0; i < textureStageCount; ++i) {
            auto& slot = p.renderer[textureSlot + i];
            slot = bindHandle(p, slot);
            if (slot == invalidTextureHandle) invalidPointer = true;
        }
        for (auto& texture : p.textures) {
            if (texture.vtable != vtable) invalidPointer = true;
            texture.vtable = 0;
        }
        hresult = savedHresult;
        currentDevice = savedDevice;
        activeStages = savedActive;
    }

    if (invalidPointer || device.invalidCallback) return Status::invalidPacket;
    std::memcpy(packet, &p, sizeof(p));
    return Status::success;
}

} // namespace ngiDraw
