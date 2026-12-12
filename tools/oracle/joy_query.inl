// Joystick.dll 0x1000 and 0x1440. The devices and allocation handles exist
// only for the duration of one call. All returned addresses are normalized.
namespace joyQuery {
using Word = uint32_t;
using Callback = Word (WINAPI*)(const Word*, Word*);
struct Packet {
    Word mode, arg, enumerated, fail, index, code, fault, calls;
    Word globals[10], caps[11], guard;
    Word guids[256][4], devices[4], extended[4], events[48][4];
};
static_assert(sizeof(Packet) == 5016);
struct Com { void** methods; Word id; };
struct Context {
    BYTE* base;
    Packet* p;
    Com input, devices[4], extended[4];
    Word allocated;
    bool invalid;
};
static thread_local Context* active;

void log(Word op, Word a, Word b = 0, Word c = 0)
{
    auto& p = *active->p;
    if (p.calls >= _countof(p.events)) {
        active->invalid = true;
        return;
    }
    auto& row = p.events[p.calls++];
    row[0] = op;
    row[1] = a;
    row[2] = b;
    row[3] = c;
}

Word reply(Word op, Word index = 0)
{
    auto& p = *active->p;
    return p.fail == op && p.index == index ? p.code : 0;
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
    auto& p = *active->p;
    if (self != &active->input || reinterpret_cast<BYTE*>(callback) != active->base + 0x1440
        || (out && out != p.guids[0])) {
        active->invalid = true;
        return 1;
    }
    for (Word i = 0; i < p.enumerated; ++i) {
        Word data[] = {0x244, 0x11110000 + i, 0x22220000 + i, 0x33330000 + i, 0x44440000 + i};
        if (callback(data, out) != 1) active->invalid = true;
    }
    return reply(2);
}

Word WINAPI device(Com* self, const Word* guid, Com** out, Word outer)
{
    auto& p = *active->p;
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
    if (i >= 4 || reinterpret_cast<Word*>(out) != active->p->extended + i) {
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
    log(8, i, out[0]);
    if (out != active->p->caps) active->invalid = true;
    for (Word j = 1; j < 11; ++j) if (out[j]) active->invalid = true;
    if (!reply(8, i))
        for (Word j = 1; j < 11; ++j) out[j] = 0xc0000000 + i * 256 + j;
    return reply(8, i);
}

Word WINAPI release(Com* self)
{
    log(9, self->id);
    return 0;
}

Word WINAPI allocate(Word flags, Word bytes)
{
    log(3, flags, bytes);
    Word id = ++active->allocated;
    if (id > 3 || bytes > (id == 1 ? 4096u : 16u)) {
        active->invalid = true;
        return 0;
    }
    if (reply(3, id)) return 0;
    auto& p = *active->p;
    std::memset(id == 1 ? p.guids[0] : id == 2 ? p.devices : p.extended, 0, bytes);
    return id;
}

Word* WINAPI lock(Word id)
{
    log(4, id);
    if (!id || reply(4, id)) return nullptr;
    auto& p = *active->p;
    return id == 1 ? p.guids[0] : id == 2 ? p.devices : p.extended;
}

Word normalize(Word word)
{
    if (!word) return 0;
    auto& p = *active->p;
    if (word == reinterpret_cast<Word>(p.guids)) return 1;
    if (word == reinterpret_cast<Word>(p.devices)) return 2;
    if (word == reinterpret_cast<Word>(p.extended)) return 3;
    if (word == reinterpret_cast<Word>(&active->input)) return 10;
    for (Word i = 0; i < 4; ++i) {
        if (word == reinterpret_cast<Word>(&active->devices[i])) return 20 + i;
        if (word == reinterpret_cast<Word>(&active->extended[i])) return 30 + i;
    }
    active->invalid = true;
    return UINT32_MAX;
}

Word WINAPI handle(Word address)
{
    Word id = normalize(address);
    log(10, id);
    return id;
}
Word WINAPI unlock(Word id) { log(11, id); return 0; }
Word WINAPI freeHandle(Word id) { log(12, id); return 0; }

// Two instructions in the failure epilogue dereference the device arrays
// even when allocation failed. Accept only those exact reads at address 0.
int cleanupFault(EXCEPTION_POINTERS* info)
{
    auto r = info->ExceptionRecord;
    const Word rva = reinterpret_cast<Word>(r->ExceptionAddress) - reinterpret_cast<Word>(active->base);
    if (r->ExceptionCode != EXCEPTION_ACCESS_VIOLATION || r->ExceptionInformation[0] != 0
        || r->ExceptionInformation[1] != 0 || (rva != 0x135f && rva != 0x137a))
        return EXCEPTION_CONTINUE_SEARCH;
    active->p->fault = rva;
    return EXCEPTION_EXECUTE_HANDLER;
}

Word invokeQuery(void* entry, Packet& p)
{
    using Entry = Word (WINAPI*)(Word*, Word*);
    __try {
        return reinterpret_cast<Entry>(entry)(&p.arg, p.mode ? p.caps : nullptr);
    } __except (cleanupFault(GetExceptionInformation())) {
        return 0;
    }
}

Status run(void* entry, BYTE* memory, Packet& p, Word& result)
{
    BYTE* base = memory - joyMemoryRva;
    if (entry != base + (p.mode < 2 ? 0x1000 : 0x1440)) return Status::invalidEntry;
    if (p.calls || p.fault || p.mode > 3 || p.enumerated > 256 || p.globals[3]
        || p.globals[4] || p.globals[5] || p.globals[6]) return Status::invalidPacket;
    if (p.mode == 1 && (((p.globals[2] >> 8) & 255) > 4
        || p.enumerated + (p.globals[2] & 255) > ((p.globals[2] >> 8) & 255)))
        return Status::invalidPacket;
    JoyGlobals globals(memory);
    std::memcpy(memory, p.globals, sizeof(p.globals));
    if (p.mode >= 2) {
        Word data[] = {0x244, 0x11110000, 0x22220000, 0x33330000, 0x44440000};
        result = reinterpret_cast<Callback>(entry)(data, p.mode == 3 ? p.guids[0] : nullptr);
        std::memcpy(p.globals, memory, sizeof(p.globals));
        return Status::success;
    }
    void* root[5] = {nullptr, nullptr, reinterpret_cast<void*>(&release),
        reinterpret_cast<void*>(&device), reinterpret_cast<void*>(&enumerate)};
    void* first[3] = {reinterpret_cast<void*>(&query), nullptr, reinterpret_cast<void*>(&release)};
    void* second[12] = {nullptr, nullptr, reinterpret_cast<void*>(&release),
        reinterpret_cast<void*>(&caps)};
    second[11] = reinterpret_cast<void*>(&format);
    Context context = {};
    context.base = base;
    context.p = &p;
    context.input = {root, 10};
    for (Word i = 0; i < 4; ++i) {
        context.devices[i] = {first, 20 + i};
        context.extended[i] = {second, 30 + i};
    }
    auto imports = reinterpret_cast<void**>(base + 0x5000);
    const Word slots[] = {0, 2, 3, 4, 5, 24};
    void* hooks[] = {reinterpret_cast<void*>(&create), reinterpret_cast<void*>(&lock),
        reinterpret_cast<void*>(&allocate), reinterpret_cast<void*>(&unlock),
        reinterpret_cast<void*>(&handle), reinterpret_cast<void*>(&freeHandle)};
    static_assert(_countof(hooks) == _countof(slots));
    void* old[_countof(slots)];
    DWORD protection, discarded;
    if (!VirtualProtect(imports, 0x64, PAGE_READWRITE, &protection))
        return Status::importProtectionChangeFailed;
    active = &context;
    for (Word i = 0; i < _countof(slots); ++i) {
        old[i] = imports[slots[i]];
        imports[slots[i]] = hooks[i];
    }
    result = invokeQuery(entry, p);
    for (Word i = 0; i < _countof(slots); ++i) imports[slots[i]] = old[i];
    const auto restored = VirtualProtect(imports, 0x64, protection, &discarded);
    std::memcpy(p.globals, memory, sizeof(p.globals));
    for (Word i = 3; i <= 6; ++i) p.globals[i] = normalize(p.globals[i]);
    for (Word i = 0; i < 4; ++i) {
        if (p.devices[i] != 0xa5a5a5a5) p.devices[i] = normalize(p.devices[i]);
        if (p.extended[i] != 0xa5a5a5a5) p.extended[i] = normalize(p.extended[i]);
    }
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
} // namespace joyQuery
