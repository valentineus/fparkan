// Joystick.dll 0x1000 (QueryJoy), 0x14a0 (CreateJoy) and 0x1970 (ReleaseJoy)
// called in sequence against one set of fake DirectInput objects. Every
// GlobalAlloc site of one table returns the same fixed block of the packet,
// as the Rust model keeps one storage per table. Pointers in the packet are
// stable ids: 1 GUIDs, 2 devices, 3 interfaces, 4 capabilities, 5 current
// state, 6 previous state, 10 DirectInput, 20+i device, 30+i interface.
// Global memory handles are 0x100 + the id of their block, so a pointer
// passed where a handle belongs shows in the log. Release returns
// 0x5e1e0000 | id << 8 and GlobalFree returns its handle, as on failure;
// the DLL ignores both, and they show only in ReleaseJoy's EAX.
namespace joyDevice {
using Word = uint32_t;
using Callback = Word (WINAPI*)(const Word*, Word*);
constexpr Word maxSteps = 8;
constexpr Word maxEvents = 256;
constexpr Word guard = 0xa5a5a5a5;
constexpr Word handleBase = 0x100;
struct Step {
    Word kind, a, b, enumerated, fail, index, code, eax, fault, calls;
    Word globals[10];
};
struct Tables {
    Word queryCaps[11], guids[4][4], caps[4][11];
    BYTE current[320], previous[320];
    Word devices[4], extended[4];
};
static_assert(sizeof(Tables) == 956);
// `tables` is the initial and final state; `after[i]` is the state after
// step i, with devices and interfaces normalized.
struct Packet {
    Word steps, globals[10];
    Step step[maxSteps];
    Tables tables, after[maxSteps];
    Word events[maxEvents][4];
};
static_assert(sizeof(Packet) == 13384);
struct Com { void** methods; Word id; };
struct Context {
    BYTE* base;
    Packet* p;
    Step* step;
    Word stepIndex, allocations, calls;
    Com input, devices[4], extended[4];
    bool invalid;
};
static thread_local Context* active;

void log(Word op, Word a, Word b = 0, Word c = 0)
{
    auto& context = *active;
    if (context.calls >= maxEvents) {
        context.invalid = true;
        return;
    }
    auto& row = context.p->events[context.calls++];
    row[0] = op;
    row[1] = a;
    row[2] = b;
    row[3] = c;
}

Word reply(Word op, Word index = 0)
{
    auto& s = *active->step;
    return s.fail == op && s.index == index ? s.code : 0;
}

BYTE* block(Word id)
{
    auto& p = active->p->tables;
    switch (id) {
    case 1: return reinterpret_cast<BYTE*>(p.guids);
    case 2: return reinterpret_cast<BYTE*>(p.devices);
    case 3: return reinterpret_cast<BYTE*>(p.extended);
    case 4: return reinterpret_cast<BYTE*>(p.caps);
    case 5: return p.current;
    case 6: return p.previous;
    default: return nullptr;
    }
}

Word normalize(Word word)
{
    if (!word) return 0;
    for (Word id = 1; id <= 6; ++id)
        if (word == reinterpret_cast<Word>(block(id))) return id;
    if (word == reinterpret_cast<Word>(&active->input)) return 10;
    for (Word i = 0; i < 4; ++i) {
        if (word == reinterpret_cast<Word>(&active->devices[i])) return 20 + i;
        if (word == reinterpret_cast<Word>(&active->extended[i])) return 30 + i;
    }
    active->invalid = true;
    return UINT32_MAX;
}

bool denormalize(Word& word)
{
    const Word id = word;
    if (!id) return true;
    if (id <= 6) word = reinterpret_cast<Word>(block(id));
    else if (id == 10) word = reinterpret_cast<Word>(&active->input);
    else if (id >= 20 && id < 24) word = reinterpret_cast<Word>(&active->devices[id - 20]);
    else if (id >= 30 && id < 34) word = reinterpret_cast<Word>(&active->extended[id - 30]);
    else return false;
    return true;
}

Word WINAPI create(Word instance, Word version, Com** out, Word outer)
{
    log(1, instance, version, outer);
    if (reinterpret_cast<BYTE*>(out) != active->base + 0x636c) active->invalid = true;
    if (!reply(1)) *out = &active->input;
    return reply(1);
}

Word WINAPI enumerate(Com* self, Word type, Callback callback, Word* out, Word flags)
{
    log(2, type, out ? 1 : 0, flags);
    auto& p = active->p->tables;
    if (self != &active->input || reinterpret_cast<BYTE*>(callback) != active->base + 0x1440
        || (out && out != p.guids[0])) {
        active->invalid = true;
        return 1;
    }
    const BYTE* counters = active->base + 0x6368;
    for (Word i = 0; i < active->step->enumerated; ++i) {
        // The Rust model stops at RVA 0x1476 before a write past the block.
        if (out && (counters[0] >= counters[1] || counters[0] >= 4)) {
            active->invalid = true;
            return 1;
        }
        const Word tag = (active->stepIndex << 8) + i;
        Word data[] = {0x244, 0x11110000 + tag, 0x22220000 + tag, 0x33330000 + tag, 0x44440000 + tag};
        if (callback(data, out) != 1) active->invalid = true;
    }
    return reply(2);
}

Word WINAPI device(Com* self, const Word* guid, Com** out, Word outer)
{
    auto& p = active->p->tables;
    for (Word i = 0; i < 4; ++i) {
        if (guid != p.guids[i]) continue;
        log(5, i, guid[0], outer);
        if (self != &active->input || reinterpret_cast<Word*>(out) != p.devices + i)
            active->invalid = true;
        if (!reply(5, i)) *out = &active->devices[i];
        return reply(5, i);
    }
    active->invalid = true;
    return 1;
}

Word WINAPI query(Com* self, BYTE* iid, Com** out)
{
    const Word i = self->id - 20;
    log(6, i, static_cast<Word>(iid - active->base));
    if (i >= 4 || reinterpret_cast<Word*>(out) != active->p->tables.extended + i) {
        active->invalid = true;
        return 1;
    }
    if (!reply(6, i)) *out = &active->extended[i];
    return reply(6, i);
}

Word WINAPI format(Com* self, BYTE* data)
{
    log(7, self->id - 30, static_cast<Word>(data - active->base));
    return reply(7, self->id - 30);
}

Word WINAPI caps(Com* self, Word* out)
{
    const Word i = self->id - 30;
    auto& p = active->p->tables;
    Word slot = UINT32_MAX;
    if (out != p.queryCaps) {
        const auto offset = reinterpret_cast<BYTE*>(out) - reinterpret_cast<BYTE*>(p.caps);
        if (offset < 0 || offset >= static_cast<ptrdiff_t>(sizeof(p.caps)) || offset % 44) {
            active->invalid = true;
            return 1;
        }
        slot = static_cast<Word>(offset / 44);
    }
    log(8, i, out[0], slot);
    for (Word j = 1; j < 11; ++j) if (out[j]) active->invalid = true;
    if (!reply(8, i))
        for (Word j = 1; j < 11; ++j) out[j] = 0xc0000000 + i * 256 + j;
    return reply(8, i);
}

Word WINAPI cooperate(Com* self, Word window, Word flags)
{
    log(13, self->id - 30, window, flags);
    return reply(13, self->id - 30);
}

Word WINAPI release(Com* self)
{
    log(9, self->id);
    return 0x5e1e0000 | self->id << 8;
}

// The sites allocate in a fixed order: QueryJoy GUIDs, devices and
// interfaces; CreateJoy GUIDs, capabilities, both states, devices, interfaces.
Word WINAPI allocate(Word flags, Word bytes)
{
    static const Word queryKinds[] = {1, 2, 3};
    static const Word createKinds[] = {1, 4, 5, 6, 2, 3};
    static const Word capacity[] = {0, 64, 16, 16, 176, 320, 320};
    log(3, flags, bytes);
    auto& context = *active;
    const Word n = context.allocations++;
    Word id = 0;
    if (context.step->kind == 0 && n < 3) id = queryKinds[n];
    if (context.step->kind == 1 && n < 6) id = createKinds[n];
    if (!id || bytes > capacity[id]) {
        context.invalid = true;
        return 0;
    }
    if (reply(3, id)) return 0;
    if (flags & GMEM_ZEROINIT) std::memset(block(id), 0, bytes);
    return handleBase + id;
}

BYTE* WINAPI lock(Word handle)
{
    log(4, handle);
    if (!handle) return nullptr;
    const Word id = handle - handleBase;
    if (id < 1 || id > 6) {
        active->invalid = true;
        return nullptr;
    }
    return reply(4, id) ? nullptr : block(id);
}

Word WINAPI handle(Word address)
{
    const Word id = normalize(address);
    log(10, id);
    return id ? handleBase + id : 0;
}
Word WINAPI unlock(Word handle) { log(11, handle); return 0; }
Word WINAPI freeHandle(Word handle) { log(12, handle); return handle; }

// Accept only the reads through null pointers that the Rust model reports.
// A table read past its requested size meets the guard and calls through
// it; the Rust model stops before that read, so the step is invalid.
int fault(EXCEPTION_POINTERS* info)
{
    auto r = info->ExceptionRecord;
    auto& s = *active->step;
    const Word rva = reinterpret_cast<Word>(r->ExceptionAddress) - reinterpret_cast<Word>(active->base);
    if (r->ExceptionCode == EXCEPTION_ACCESS_VIOLATION && r->ExceptionInformation[1] == guard) {
        active->invalid = true;
        s.fault = UINT32_MAX;
        return EXCEPTION_EXECUTE_HANDLER;
    }
    Word address = 0;
    bool known = false;
    if (s.kind == 0) known = rva == 0x135f || rva == 0x137a;
    if (s.kind == 1) known = rva == 0x16cf || rva == 0x16ea || rva == 0x181c;
    if (s.kind == 2) {
        known = rva == 0x198f || rva == 0x19aa;
        address = s.a * 4;
    }
    if (r->ExceptionCode != EXCEPTION_ACCESS_VIOLATION || !known
        || r->ExceptionInformation[0] != 0 || r->ExceptionInformation[1] != address)
        return EXCEPTION_CONTINUE_SEARCH;
    s.fault = rva;
    return EXCEPTION_EXECUTE_HANDLER;
}

// ReleaseJoy is void; reading its result through a Word-returning pointer
// records EAX at `ret 4`.
Word invokeStep(BYTE* base, Packet& p, Step& s)
{
    using Query = Word (WINAPI*)(Word*, Word*);
    using Create = Word (WINAPI*)(Word, Word);
    using Release = Word (WINAPI*)(Word);
    __try {
        if (s.kind == 0) return reinterpret_cast<Query>(base + 0x1000)(&s.a, s.b ? p.tables.queryCaps : nullptr);
        if (s.kind == 1) return reinterpret_cast<Create>(base + 0x14a0)(s.a, s.b);
        return reinterpret_cast<Release>(base + 0x1970)(s.a);
    } __except (fault(GetExceptionInformation())) {
        return 0;
    }
}

void snapshot(const BYTE* memory, Word* globals)
{
    std::memcpy(globals, memory, 40);
    for (Word i = 3; i < 10; ++i) globals[i] = normalize(globals[i]);
}

void normalizeTables(Tables& t)
{
    for (Word i = 0; i < 4; ++i) {
        if (t.devices[i] != guard) t.devices[i] = normalize(t.devices[i]);
        if (t.extended[i] != guard) t.extended[i] = normalize(t.extended[i]);
    }
}

Status run(void* entry, BYTE* memory, Packet& p, Word& result)
{
    BYTE* base = memory - joyMemoryRva;
    if (entry != base + 0x14a0) return Status::invalidEntry;
    if (!p.steps || p.steps > maxSteps) return Status::invalidPacket;
    for (Word i = 0; i < p.steps; ++i)
        if (p.step[i].kind > 2 || p.step[i].fault) return Status::invalidPacket;

    void* root[5] = {nullptr, nullptr, reinterpret_cast<void*>(&release),
        reinterpret_cast<void*>(&device), reinterpret_cast<void*>(&enumerate)};
    void* first[3] = {reinterpret_cast<void*>(&query), nullptr, reinterpret_cast<void*>(&release)};
    void* second[14] = {nullptr, nullptr, reinterpret_cast<void*>(&release),
        reinterpret_cast<void*>(&caps)};
    second[11] = reinterpret_cast<void*>(&format);
    second[13] = reinterpret_cast<void*>(&cooperate);
    Context context = {};
    context.base = base;
    context.p = &p;
    context.input = {root, 10};
    for (Word i = 0; i < 4; ++i) {
        context.devices[i] = {first, 20 + i};
        context.extended[i] = {second, 30 + i};
    }
    active = &context;
    Word globals[10];
    std::memcpy(globals, p.globals, sizeof(globals));
    bool valid = true;
    for (Word i = 3; i < 10; ++i) valid = denormalize(globals[i]) && valid;
    for (Word i = 0; i < 4; ++i) {
        if (p.tables.devices[i] != guard) valid = denormalize(p.tables.devices[i]) && valid;
        if (p.tables.extended[i] != guard) valid = denormalize(p.tables.extended[i]) && valid;
    }
    if (!valid) {
        active = nullptr;
        return Status::invalidPacket;
    }

    JoyGlobals saved(memory);
    std::memcpy(memory, globals, sizeof(globals));
    auto imports = reinterpret_cast<void**>(base + 0x5000);
    const Word slots[] = {0, 2, 3, 4, 5, 24};
    void* hooks[] = {reinterpret_cast<void*>(&create), reinterpret_cast<void*>(&lock),
        reinterpret_cast<void*>(&allocate), reinterpret_cast<void*>(&unlock),
        reinterpret_cast<void*>(&handle), reinterpret_cast<void*>(&freeHandle)};
    static_assert(_countof(hooks) == _countof(slots));
    void* old[_countof(slots)];
    DWORD protection, discarded;
    if (!VirtualProtect(imports, 0x64, PAGE_READWRITE, &protection)) {
        active = nullptr;
        return Status::importProtectionChangeFailed;
    }
    for (Word i = 0; i < _countof(slots); ++i) {
        old[i] = imports[slots[i]];
        imports[slots[i]] = hooks[i];
    }
    Word executed = 0;
    for (Word i = 0; i < p.steps; ++i) {
        Step& s = p.step[i];
        context.step = &s;
        context.stepIndex = i;
        context.allocations = 0;
        s.eax = invokeStep(base, p, s);
        s.calls = context.calls;
        snapshot(memory, s.globals);
        p.after[i] = p.tables;
        normalizeTables(p.after[i]);
        ++executed;
        if (s.fault || context.invalid) break;
    }
    for (Word i = 0; i < _countof(slots); ++i) imports[slots[i]] = old[i];
    const auto restored = VirtualProtect(imports, 0x64, protection, &discarded);
    snapshot(memory, p.globals);
    normalizeTables(p.tables);
    result = executed;
    active = nullptr;
    if (!restored) return Status::importProtectionRestoreFailed;
    return context.invalid ? Status::invalidJoystickCall : Status::success;
}

Status invoke(void* entry, BYTE* memory, BYTE* bytes, Word& result)
{
    Packet p;
    std::memcpy(&p, bytes, sizeof(p));
    AcquireSRWLockExclusive(&settingsLock);
    Status status = run(entry, memory, p, result);
    ReleaseSRWLockExclusive(&settingsLock);
    std::memcpy(bytes, &p, sizeof(p));
    return status;
}
} // namespace joyDevice
