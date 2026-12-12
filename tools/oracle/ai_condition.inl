// GOG ai.dll. Follow one record from handler 20 or 27 through the problem
// tick. Only the external object manager and its object are supplied here.
namespace aiCondition {

struct Packet {
    uint32_t tag, subtype, payload, present, busy, reply, owner;
    uint32_t handlerFlag, count, writtenTag, writtenSubtype, writtenPayload, initialCompletion;
    uint32_t calls, key, completion, remaining, kind, counter, cursor;
};

struct Interface {
    uint32_t* vtable;
    Packet* packet;
};

uint32_t address(const void* ptr) { return reinterpret_cast<uint32_t>(ptr); }

Interface* __stdcall find(Interface* self, uint32_t key)
{
    Packet& p = *self->packet;
    p.calls = (p.calls << 8) | 0x1c;
    p.key = key;
    return p.present ? self : nullptr;
}

uint32_t __stdcall busy(Interface* self)
{
    Packet& p = *self->packet;
    p.calls = (p.calls << 8) | 0x10;
    return p.busy;
}

float __stdcall query(Interface* self, uint32_t* data)
{
    Packet& p = *self->packet;
    p.calls = (p.calls << 8) | 0x18;
    data[0] = p.reply;
    return -7.0f;
}

uint32_t __stdcall owner(Interface* self)
{
    Packet& p = *self->packet;
    p.calls = (p.calls << 8) | 0x44;
    return p.owner;
}

// The problem index comes from operand 0 for handler 20, AI+0x868 for 27.
void append(void* entry, bool explicitIndex, uint32_t* ai, uint32_t* problem, Packet& p)
{
    uint32_t vars[4][12] = {};
    const uint32_t values[] = {0, p.tag, p.subtype, p.payload};
    for (unsigned i = 0; i < 4; ++i) {
        vars[i][2] = 1;
        vars[i][8] = address(&values[i]);
    }
    uint32_t refs[] = {0, 1, 2, 3};
    uint32_t instruction[8] = {};
    uint32_t event[5] = {};
    instruction[5] = address(refs + (explicitIndex ? 0 : 1));
    event[4] = address(instruction);
    ai[0x0c / 4] = address(event);
    ai[0x1c / 4] = 4;
    ai[0x24 / 4] = address(vars);
    ai[0x50 / 4] = 0xffffffff;
    ai[0xa4 / 4] = 1;
    ai[0xac / 4] = address(problem);
    ai[0x868 / 4] = address(vars[0]);
    reinterpret_cast<void (__thiscall *)(void*)>(entry)(ai);
    p.handlerFlag = ai[0x50 / 4];
}

void tick(BYTE* base, uint32_t* problem, uint32_t* condition, Packet& p)
{
    auto& index = *reinterpret_cast<uint32_t*>(base + 0x550b4);
    auto& member = *reinterpret_cast<uint32_t*>(base + 0x54f4c);
    const auto savedIndex = index;
    const auto savedMember = member;
    p.count = problem[0x38 / 4];
    p.writtenTag = condition[0];
    p.writtenSubtype = condition[1];
    p.writtenPayload = condition[2];
    p.initialCompletion = condition[3] & 0xff;
    p.calls = p.key = 0;
    reinterpret_cast<void (__thiscall *)(void*)>(base + 0x4ee0)(problem);
    p.completion = condition[3] & 0xff;
    p.remaining = problem[0x38 / 4];
    p.kind = problem[0];
    p.counter = problem[0x24 / 4];
    p.cursor = index;
    index = savedIndex;
    member = savedMember;
}

Status invoke(void* entry, BYTE* memory, BYTE* packet, uint16_t& control, uint32_t& result)
{
    BYTE* base = memory - 0x550b4;
    Packet& p = *reinterpret_cast<Packet*>(packet);
    // Invalid subtype leaves an uninitialized stack word. Group index equal
    // to count reaches the original C++ exception path, outside this fixture.
    if (p.subtype > 1 || ((p.tag == 4 || p.tag == 5) && p.subtype == 1 && p.payload == 1))
        return Status::invalidPacket;
    uint32_t ai[0x86c / 4] = {}, problem[25] = {}, condition[4] = {};
    uint32_t* context = ai + 0x7c / 4;
    using Init = void* (__thiscall *)(void*, void*, int, int, int, int, int, int, int);
    reinterpret_cast<Init>(base + 0x4e50)(problem, context, 9, 0, 100, 1, 0, 0, 0);
    problem[0x3c / 4] = 1;
    problem[0x40 / 4] = address(condition);
    append(entry, entry == base + 0x93aa, ai, problem, p);
    uint32_t slots[18] = {};
    slots[0x1c / 4] = reinterpret_cast<uint32_t>(&find);
    slots[0x10 / 4] = reinterpret_cast<uint32_t>(&busy);
    slots[0x18 / 4] = reinterpret_cast<uint32_t>(&query);
    slots[0x44 / 4] = reinterpret_cast<uint32_t>(&owner);
    Interface object = {slots, &p};
    uint32_t children[] = {0xffffffff, 0};
    uint32_t group[] = {0, 0, 0, 0, 2, 2, address(children), 16};
    uint32_t unit[8] = {0, 0x81234567};
    context[0] = 3;
    context[0x35c / 4] = address(&object);
    context[0x14 / 4] = 1;
    context[0x1c / 4] = address(unit);
    problem[0x50 / 4] = 1;
    problem[0x58 / 4] = address(group);
    tick(base, problem, condition, p);
    control = readControlWord();
    result = 0;
    return Status::success;
}

} // namespace aiCondition
