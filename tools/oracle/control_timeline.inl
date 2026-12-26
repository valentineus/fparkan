// Control.dll RVA 0x21a30. Rebuild the device, binding table and provider
// locally. Only current words and ordered callback records cross the wire.
namespace controlTimeline {

using Word = uint32_t;
constexpr size_t maxRows = 4;
struct Row {
    Word node, bindingFlags, authoredFlags, previous, target, current;
};
struct Trace {
    Word kind, node, value, extra;
};
struct Packet {
    Word now, start, end, inverse, count, offset;
    Row rows[maxRows];
    Word traceCount;
    Trace traces[16];
    Word status;
};
static_assert(sizeof(Packet) == 384);

struct Track {
    Word binding, current, previous, target, untouched;
};
struct Authored {
    Word unused[8], flags;
};
struct Binding {
    Authored* row;
    Word node, unused[2], flags;
};
static_assert(sizeof(Track) == 0x14 && sizeof(Binding) == 0x14);
static_assert(offsetof(Authored, flags) == 0x20);

struct TraceState {
    std::array<Trace, 16> events{};
    size_t count = 0;
    bool overflow = false;
    Word offsetBits = 0;
};
struct Provider {
    Word* methods;
    TraceState* trace;
};
struct Device {
    std::array<Word, 0x44 / 4> words{};
    TraceState* trace;
};
static_assert(offsetof(Device, trace) == 0x44);

static void record(TraceState& trace, Word kind, Word node, Word value, Word extra = 0)
{
    if (trace.count == trace.events.size()) {
        trace.overflow = true;
        return;
    }
    trace.events[trace.count++] = {kind, node, value, extra};
}

static void __fastcall raw(Provider* self, Word node, Word value) { record(*self->trace, 1, node, value); }
static void __fastcall pose(Provider* self, Word node, Word value, Word weight)
{
    record(*self->trace, 3, node, value, weight);
}
static void __stdcall event(Provider* self, Word node, Word code, Word mask)
{
    record(*self->trace, 4, node, code, mask);
}
static float __fastcall offset(Device* self, void*)
{
    record(*self->trace, 2, 0, self->trace->offsetBits);
    float value;
    std::memcpy(&value, &self->trace->offsetBits, sizeof(value));
    return value;
}

Status invoke(void* entry, BYTE* memory, BYTE* packet, uint32_t& result)
{
    if (memory) return Status::invalidMemory;
    Packet p;
    std::memcpy(&p, packet, sizeof(p));
    // A first-row link would read before the track array.
    if (p.count > maxRows || (p.count && (p.rows[0].bindingFlags & 0x40))) {
        result = 1;
        return Status::success;
    }

    std::array<Track, maxRows> tracks{};
    std::array<Authored, maxRows> authored{};
    std::array<Binding, maxRows> bindings{};
    std::array<Word, 13> deviceMethods{};
    std::array<Word, 12> providerMethods{};
    std::array<Word, 2> descriptor{};
    TraceState trace;
    trace.offsetBits = p.offset;
    Device device{{}, &trace};
    Provider provider{providerMethods.data(), &trace};

    for (Word i = 0; i < p.count; ++i) {
        const auto& row = p.rows[i];
        tracks[i] = {i, row.current, row.previous, row.target, 0x6a5b4c3d};
        authored[i].flags = row.authoredFlags;
        bindings[i] = {&authored[i], row.node, {}, row.bindingFlags};
    }
    deviceMethods[0x30 / 4] = reinterpret_cast<Word>(&offset);
    providerMethods[0x20 / 4] = reinterpret_cast<Word>(&event);
    providerMethods[0x28 / 4] = reinterpret_cast<Word>(&pose);
    providerMethods[0x2c / 4] = reinterpret_cast<Word>(&raw);
    descriptor[1] = reinterpret_cast<Word>(bindings.data());
    device.words[0] = reinterpret_cast<Word>(deviceMethods.data());
    device.words[0x0c / 4] = p.start;
    device.words[0x10 / 4] = p.end;
    device.words[0x14 / 4] = p.inverse;
    device.words[0x1c / 4] = reinterpret_cast<Word>(tracks.data());
    device.words[0x20 / 4] = p.count;
    device.words[0x28 / 4] = reinterpret_cast<Word>(descriptor.data());
    device.words[0x40 / 4] = reinterpret_cast<Word>(&provider);

    const auto oldTracks = tracks;
    const auto oldAuthored = authored;
    const auto oldBindings = bindings;
    const auto oldDevice = device;
    const auto oldProvider = provider;
    const auto oldDescriptor = descriptor;
    const auto oldDeviceMethods = deviceMethods;
    const auto oldProviderMethods = providerMethods;

    using Entry = void (__thiscall*)(void*, Word);
    reinterpret_cast<Entry>(entry)(&device, p.now);
    uint16_t status, control;
    __asm fnstsw status
    __asm fnstcw control
    if (trace.overflow || control != 0x007f || (status & 0x3800)) return Status::invalidEntry;
    for (Word i = 0; i < p.count; ++i) {
        p.rows[i].current = tracks[i].current;
        tracks[i].current = oldTracks[i].current;
    }
    if (std::memcmp(tracks.data(), oldTracks.data(), sizeof(tracks)) ||
        std::memcmp(authored.data(), oldAuthored.data(), sizeof(authored)) ||
        std::memcmp(bindings.data(), oldBindings.data(), sizeof(bindings)) ||
        std::memcmp(&device, &oldDevice, sizeof(device)) ||
        std::memcmp(&provider, &oldProvider, sizeof(provider)) ||
        descriptor != oldDescriptor || deviceMethods != oldDeviceMethods ||
        providerMethods != oldProviderMethods) return Status::invalidMemory;
    p.traceCount = static_cast<Word>(trace.count);
    for (size_t i = 0; i < trace.count; ++i) p.traces[i] = trace.events[i];
    p.status = status;
    std::memcpy(packet, &p, sizeof(p));
    result = 0;
    return Status::success;
}

} // namespace controlTimeline

// Control.dll RVA 0x221b0. The only writable device word is +0x14.
namespace controlTimelineInverse {

struct Packet {
    std::array<uint32_t, 12> device;
    uint32_t status;
};
static_assert(sizeof(Packet) == 52);

Status invoke(void* entry, BYTE* memory, BYTE* packet, uint32_t& result)
{
    if (memory) return Status::invalidMemory;
    Packet p;
    std::memcpy(&p, packet, sizeof(p));
    auto before = p.device;
    using Entry = void (__thiscall*)(void*);
    reinterpret_cast<Entry>(entry)(p.device.data());
    uint16_t status, control;
    __asm fnstsw status
    __asm fnstcw control
    if (control != 0x007f || (status & 0x3800)) return Status::invalidEntry;
    before[5] = p.device[5];
    if (before != p.device) return Status::invalidMemory;
    p.status = status;
    std::memcpy(packet, &p, sizeof(p));
    result = 0;
    return Status::success;
}

} // namespace controlTimelineInverse

// Control.dll RVA 0x219b0. Bindings are shared by source-track indices.
namespace controlTimelineKeys {

using Word = uint32_t;
using Track = controlTimeline::Track;
using Authored = controlTimeline::Authored;
using Binding = controlTimeline::Binding;
struct BindingWord {
    Word node, bindingFlags, authoredFlags, initial;
};
struct InitPacket {
    Word count, bindingCount;
    BindingWord bindings[4];
    Track tracks[4];
    Word status;
};
struct TargetPacket {
    Track track;
    Word target, status;
};
static_assert(sizeof(InitPacket) == 156 && sizeof(TargetPacket) == 28);

Status initialize(void* entry, BYTE* memory, BYTE* packet, Word& result)
{
    if (memory) return Status::invalidMemory;
    InitPacket p;
    std::memcpy(&p, packet, sizeof(p));
    if (p.count > 4 || p.bindingCount > 4) {
        result = 1;
        return Status::success;
    }
    for (Word i = 0; i < p.count; ++i) {
        if (p.tracks[i].binding >= p.bindingCount) {
            result = 1;
            return Status::success;
        }
    }

    std::array<Track, 4> tracks;
    std::memcpy(tracks.data(), p.tracks, sizeof(p.tracks));
    std::array<Authored, 4> authored{};
    std::array<Binding, 4> bindings{};
    for (Word i = 0; i < p.bindingCount; ++i) {
        const auto& source = p.bindings[i];
        authored[i].unused[3] = source.initial;
        authored[i].flags = source.authoredFlags;
        bindings[i] = {&authored[i], source.node, {}, source.bindingFlags};
    }
    std::array<Word, 2> table{0x10203040, reinterpret_cast<Word>(bindings.data())};
    std::array<Word, 0x30 / 4> device{};
    device[0x1c / 4] = reinterpret_cast<Word>(tracks.data());
    device[0x20 / 4] = p.count;
    device[0x28 / 4] = reinterpret_cast<Word>(table.data());
    const auto oldTracks = tracks;
    const auto oldAuthored = authored;
    const auto oldBindings = bindings;
    const auto oldTable = table;
    const auto oldDevice = device;
    using Entry = void (__thiscall*)(void*);
    reinterpret_cast<Entry>(entry)(device.data());
    uint16_t status, control;
    __asm fnstsw status
    __asm fnstcw control
    if (control != 0x007f || (status & 0x3800)) return Status::invalidEntry;
    for (Word i = 0; i < p.count; ++i) {
        p.tracks[i] = tracks[i];
        if ((tracks[i].untouched ^ oldTracks[i].untouched) & 0xffffff00u) return Status::invalidMemory;
        tracks[i].current = oldTracks[i].current;
        tracks[i].previous = oldTracks[i].previous;
        tracks[i].target = oldTracks[i].target;
        tracks[i].untouched = oldTracks[i].untouched;
    }
    if (std::memcmp(tracks.data(), oldTracks.data(), sizeof(tracks)) ||
        std::memcmp(authored.data(), oldAuthored.data(), sizeof(authored)) ||
        std::memcmp(bindings.data(), oldBindings.data(), sizeof(bindings)) ||
        table != oldTable || device != oldDevice) return Status::invalidMemory;
    p.status = status;
    std::memcpy(packet, &p, sizeof(p));
    result = 0;
    return Status::success;
}

Status setTarget(void* entry, BYTE* memory, BYTE* packet, Word& result)
{
    if (memory) return Status::invalidMemory;
    TargetPacket p;
    std::memcpy(&p, packet, sizeof(p));
    const Track before = p.track;
    using Entry = void (__thiscall*)(Track*, Word);
    reinterpret_cast<Entry>(entry)(&p.track, p.target);
    uint16_t status, control;
    __asm fnstsw status
    __asm fnstcw control
    if (control != 0x007f || (status & 0x3800)) return Status::invalidEntry;
    if (p.track.binding != before.binding || p.track.current != before.current ||
        p.track.untouched != before.untouched) return Status::invalidMemory;
    p.status = status;
    std::memcpy(packet, &p, sizeof(p));
    result = 0;
    return Status::success;
}

} // namespace controlTimelineKeys

// Control.dll RVA 0x22120. Two calls share the device's end and x87 status.
namespace controlTimelineDeadline {

using Word = uint32_t;
using Track = controlTimeline::Track;
using Authored = controlTimeline::Authored;
using Binding = controlTimeline::Binding;
struct BindingWord {
    Word node, bindingFlags, authoredFlags, initial, rate;
};
struct Reply {
    Word end, status;
};
struct Packet {
    Word start, end, inverse, bindingCount, rowCount;
    Word position0, multiplier0, position1, multiplier1;
    BindingWord bindings[4];
    Track tracks[4];
    Reply replies[2];
};
static_assert(sizeof(Packet) == 212 && offsetof(Packet, replies) == 196);

Status invoke(void* entry, BYTE* memory, BYTE* packet, Word& result)
{
    if (memory) return Status::invalidMemory;
    Packet p;
    std::memcpy(&p, packet, sizeof(p));
    if (p.bindingCount < 2 || p.bindingCount > 4 || p.rowCount < 2 || p.rowCount > 4 ||
        p.position0 >= p.rowCount || p.position1 >= p.rowCount) {
        result = 1;
        return Status::success;
    }
    for (Word i = 0; i < p.rowCount; ++i) {
        if (p.tracks[i].binding >= p.bindingCount) {
            result = 1;
            return Status::success;
        }
    }
    std::array<Track, 4> tracks;
    std::memcpy(tracks.data(), p.tracks, sizeof(p.tracks));
    std::array<Authored, 4> authored{};
    std::array<Binding, 4> bindings{};
    for (Word i = 0; i < p.bindingCount; ++i) {
        const auto& source = p.bindings[i];
        authored[i].unused[3] = source.initial;
        authored[i].unused[6] = source.rate;
        authored[i].flags = source.authoredFlags;
        bindings[i] = {&authored[i], source.node, {}, source.bindingFlags};
    }
    std::array<Word, 2> table{0x10203040, reinterpret_cast<Word>(bindings.data())};
    std::array<Word, 0x30 / 4> device{};
    device[0x0c / 4] = p.start;
    device[0x10 / 4] = p.end;
    device[0x14 / 4] = p.inverse;
    device[0x1c / 4] = reinterpret_cast<Word>(tracks.data());
    device[0x20 / 4] = p.rowCount;
    device[0x28 / 4] = reinterpret_cast<Word>(table.data());
    const auto oldTracks = tracks;
    const auto oldAuthored = authored;
    const auto oldBindings = bindings;
    const auto oldTable = table;
    using Entry = void (__thiscall*)(void*, Word, Word);
    const auto invoke = reinterpret_cast<Entry>(entry);
    const Word positions[] = {p.position0, p.position1};
    const Word multipliers[] = {p.multiplier0, p.multiplier1};
    for (size_t i = 0; i < 2; ++i) {
        auto oldDevice = device;
        invoke(device.data(), positions[i], multipliers[i]);
        uint16_t status, control;
        __asm fnstsw status
        __asm fnstcw control
        if (control != 0x007f || (status & 0x3800)) return Status::invalidEntry;
        p.replies[i] = {device[0x10 / 4], status};
        oldDevice[0x10 / 4] = device[0x10 / 4];
        if (device != oldDevice || table != oldTable ||
            std::memcmp(tracks.data(), oldTracks.data(), sizeof(tracks)) ||
            std::memcmp(authored.data(), oldAuthored.data(), sizeof(authored)) ||
            std::memcmp(bindings.data(), oldBindings.data(), sizeof(bindings)))
            return Status::invalidMemory;
    }
    std::memcpy(packet, &p, sizeof(p));
    result = 0;
    return Status::success;
}

} // namespace controlTimelineDeadline
