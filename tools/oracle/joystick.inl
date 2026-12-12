constexpr uint32_t joyMemoryRva = 0x6360;
constexpr uint32_t joyMemoryLength = 40;
constexpr uint32_t joyTableOffset = 0x14;
constexpr uint32_t joyStateSize = 80;

uint32_t joyWord(const BYTE* address)
{
    uint32_t word;
    std::memcpy(&word, address, sizeof(word));
    return word;
}

struct JoyGlobals {
    BYTE* memory;
    BYTE original[joyMemoryLength];
    BYTE expected[joyMemoryLength];

    explicit JoyGlobals(BYTE* memory) : memory(memory)
    {
        std::memcpy(original, memory, sizeof(original));
        std::memcpy(expected, original, sizeof(expected));
    }

    ~JoyGlobals() { std::memcpy(memory, original, sizeof(original)); }

    template<class T>
    void set(uint32_t offset, T value)
    {
        std::memcpy(memory + offset, &value, sizeof(value));
        std::memcpy(expected + offset, &value, sizeof(value));
    }

    bool unchanged(uint32_t start = 0) const
    {
        return std::memcmp(memory + start, expected + start, sizeof(expected) - start) == 0;
    }
};

template<class Context>
struct JoyDevice {
    void* const* methods;
    uint32_t index;
    Context* context;
};

struct JoyRangeContext {
    uint32_t results[2];
    BYTE* log;
    uint32_t calls;
    bool invalidCall;
};

uint32_t WINAPI recordJoyProperty(JoyDevice<JoyRangeContext>* device, uint32_t property, const BYTE* payload)
{
    auto& context = *device->context;
    const uint32_t size = payload ? joyWord(payload) : 0;
    if (context.calls >= _countof(context.results) || (size != 20 && size != 24)) {
        context.invalidCall = true;
        return 1;
    }
    const uint32_t header[] = {device->index, property};
    BYTE* row = context.log + 32 * context.calls;
    std::memcpy(row, header, sizeof(header));
    std::memcpy(row + sizeof(header), payload, size);
    return context.results[context.calls++];
}

Status joyRange(void* entry, BYTE* memory, BYTE* packet, uint32_t length, uint16_t& control, uint32_t& result)
{
    if (length != 100 || joyWord(packet) > 255) {
        return Status::invalidPacket;
    }

    using Device = JoyDevice<JoyRangeContext>;
    using Entry = uint32_t (WINAPI *)(uint32_t, uint32_t, uint32_t, uint32_t, uint32_t);
    void* methods[7] = {};
    methods[6] = reinterpret_cast<void*>(&recordJoyProperty);
    JoyRangeContext context = {{joyWord(packet + 20), joyWord(packet + 24)}, packet + 36, 0, false};
    const uint32_t index = joyWord(packet);
    Device device = {methods, index, &context};
    Device* table[256] = {};
    table[index] = &device;

    JoyGlobals globals(memory);
    globals.set(0, joyWord(packet + 28));
    globals.set(joyTableOffset, &table[0]);
    result = reinterpret_cast<Entry>(entry)(index, joyWord(packet + 4), joyWord(packet + 8),
        joyWord(packet + 12), joyWord(packet + 16));
    control = readControlWord();
    std::memcpy(packet + 28, memory, 4);
    std::memcpy(packet + 32, &context.calls, sizeof(context.calls));
    if (!globals.unchanged(4)) {
        return Status::changedJoystickGlobals;
    }
    return context.invalidCall ? Status::invalidJoystickCall : Status::success;
}

struct JoyPeekContext {
    const BYTE* samples;
    const BYTE* arguments;
    BYTE* current;
    BYTE* log;
    uint32_t count;
    uint32_t calls;
    bool invalidCall;
};

using JoyPeekDevice = JoyDevice<JoyPeekContext>;

uint32_t recordJoyCall(JoyPeekDevice* device, uint32_t slot, uint32_t size, uint32_t offset, uint32_t resultOffset)
{
    auto& context = *device->context;
    if (context.calls >= 4 * context.count) {
        context.invalidCall = true;
        return 1;
    }
    const uint32_t row[] = {device->index, slot, size, offset};
    std::memcpy(context.log + sizeof(row) * context.calls++, row, sizeof(row));
    return joyWord(context.arguments + 20 * device->index + resultOffset);
}

uint32_t WINAPI joyAcquire(JoyPeekDevice* device) { return recordJoyCall(device, 0x1c, 0, 0, 4); }
uint32_t WINAPI joyPoll(JoyPeekDevice* device) { return recordJoyCall(device, 0x64, 0, 0, 8); }
uint32_t WINAPI joyUnacquire(JoyPeekDevice* device) { return recordJoyCall(device, 0x20, 0, 0, 16); }

uint32_t WINAPI joyGetDeviceState(JoyPeekDevice* device, uint32_t size, BYTE* output)
{
    auto& context = *device->context;
    const uint32_t offset = reinterpret_cast<uintptr_t>(output) - reinterpret_cast<uintptr_t>(context.current);
    const uint32_t capacity = joyStateSize * context.count;
    const uint32_t copy = joyWord(context.arguments + 20 * device->index);
    if (offset > capacity || size > capacity - offset || copy > size) {
        context.invalidCall = true;
        return 1;
    }
    std::memcpy(output, context.samples + joyStateSize * device->index, copy);
    return recordJoyCall(device, 0x24, size, offset, 12);
}

Status joyPeek(void* entry, BYTE* memory, BYTE* packet, uint32_t length, uint16_t& control, uint32_t& result)
{
    if (length < 16) {
        return Status::invalidPacket;
    }
    const uint32_t count = joyWord(packet);
    const uint32_t tablePresent = joyWord(packet + 4);
    if (count > 255 || length != 16 + 1828 * count || tablePresent > 1) {
        return Status::invalidPacket;
    }

    // Each section contains one field of the given width for every device.
    const BYTE* present = packet + 16;
    BYTE* caps = packet + 16 + 4 * count;
    const BYTE* samples = caps + 44 * count;
    const BYTE* arguments = samples + joyStateSize * count;
    BYTE* current = packet + 16 + 148 * count;
    BYTE* previous = current + joyStateSize * count;
    BYTE* log = previous + joyStateSize * count;
    BYTE* messages = log + 64 * count;

    void* methods[26] = {};
    methods[7] = reinterpret_cast<void*>(&joyAcquire);
    methods[8] = reinterpret_cast<void*>(&joyUnacquire);
    methods[9] = reinterpret_cast<void*>(&joyGetDeviceState);
    methods[25] = reinterpret_cast<void*>(&joyPoll);
    JoyPeekContext context = {samples, arguments, current, log, count, 0, false};
    JoyPeekDevice devices[255];
    JoyPeekDevice* table[255];
    for (uint32_t i = 0; i < count; ++i) {
        const uint32_t enabled = joyWord(present + 4 * i);
        const BYTE* capability = caps + 44 * i;
        if (enabled > 1 || capability[12] > 8 || capability[16] > 32 || capability[20] > 4
            || joyWord(arguments + 20 * i) > joyStateSize) {
            return Status::invalidPacket;
        }
        devices[i] = {methods, i, &context};
        table[i] = enabled ? &devices[i] : nullptr;
    }

    JoyGlobals globals(memory);
    globals.set(9, static_cast<BYTE>(count));
    globals.set(joyTableOffset, tablePresent ? &table[0] : nullptr);
    globals.set(0x1c, current);
    globals.set(0x20, previous);
    globals.set(0x24, caps);

    uint32_t messageCount = joyWord(packet + 8);
    using Entry = uint32_t (WINAPI *)(void*, uint32_t*);
    result = reinterpret_cast<Entry>(entry)(messages, &messageCount);
    control = readControlWord();
    std::memcpy(packet + 8, &messageCount, sizeof(messageCount));
    std::memcpy(packet + 12, &context.calls, sizeof(context.calls));
    if (!globals.unchanged()) {
        return Status::changedJoystickGlobals;
    }
    return context.invalidCall || messageCount > 52 * count ? Status::invalidJoystickCall : Status::success;
}

Status joystick(uint32_t abi, void* entry, BYTE* memory, BYTE* packet, uint32_t length,
    uint16_t& control, uint32_t& result)
{
    const uintptr_t base = reinterpret_cast<uintptr_t>(memory) - joyMemoryRva;
    const uintptr_t expectedEntry = abi == joyRangeAbi ? 0x1ad0 : 0x1b90;
    if (reinterpret_cast<uintptr_t>(entry) - base != expectedEntry) {
        return Status::invalidEntry;
    }
    return abi == joyRangeAbi ? joyRange(entry, memory, packet, length, control, result)
                              : joyPeek(entry, memory, packet, length, control, result);
}
