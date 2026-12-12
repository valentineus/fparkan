// Ngi32.dll renderer vtable 0x315e0 methods without object creation and the
// driver caps helper 0x54b0. Fake IDirectDraw7, IDirectDrawSurface7 and
// IDirect3DDevice7 objects and the Sleep, GetClientRect and ClientToScreen
// imports log every call and return scripted values.
//
// Packet, 1432 little-endian words (word index: field):
//   0      rva       method RVA, must equal the entry
//   1      edx       EDX argument: raw value, pointer tag, or 0 when unused
//   2..5   args      stack arguments after `this`; args[0] is the first one.
//                    Unused ones must be 0.
//   6      eax       out: EAX after the call, addresses as tags
//   7      control   in/out x87 control word (in: cw & 0xe0c0 == 0x0040)
//   8      status    in/out x87 status word (in: no ES/B bit)
//   9      tags      in/out x87 tag word
//   10     hresult   in/out .data 0x3a464
//   11     driverPtr in/out .data 0x3a478: 0 or 0x00b00000
//   12     draw      in/out .data 0x3a480: 0 or IDirectDraw7 handle
//   13     device    in/out .data 0x3a488: 0 or IDirect3DDevice7 handle
//   14     window    in/out .data 0x3a49c HWND (raw)
//   15     calls     out: number of log rows (in: 0)
//   16..24 formats   in/out flag word of format entry i (.data 0x34490 + 0x44*i)
//   25     writes    bit i: call i (a Get* method) writes `fill` to its out pointer
//   26..29 client    rect written by every GetClientRect
//   30..31 origin    added (wrapping) to the point by every ClientToScreen
//   32..43 replies   return value of call i
//   44..63 st        x87 register image (FNSAVE order, 80 bytes)
//   64..89 fill      out data of GetClipPlane (4), GetMaterial (17), GetLight (26),
//                    GetLightEnable (1) when the call's `writes` bit is set
//   90..127 buffer   free words for pointer arguments
//   128..690 renderer 0x8cc-byte renderer image; word 0 must be 0x100315e0,
//                    word 3 is the primary surface handle (0 = null)
//   691..1018 driver 0x520-byte driver record; word 5 normally 0x00b00520
//   1019..1022 guid  16 bytes the record's word 5 points at (0x00b00520)
//   1023   pad       must be 0
//   1024..1431 log   12 rows of 34 words, in: all 0. Row: handle of the called
//                    object (0 for an import), vtable offset (import: IAT RVA
//                    0x31064 Sleep, 0x31144 GetClientRect, 0x3113c ClientToScreen),
//                    six arguments after `this`, then 26 words of data the callee
//                    reads through pointer arguments (0 where none).
//
// Pointer tags, in arguments and in every reported address:
//   0x00a00000 + k renderer byte k (`this`), 0x00b00000 + k driver record byte k
//   (k < 0x530, the GUID at 0x520), 0x00c00000 | k packet byte k, 0x00d00000 | k
//   the callee's stack k bytes below ESP at the CALL (output only), 0x100315e0
//   renderer vtable, and the packet handles of the fake objects.
namespace ngiRender {

using Word = uint32_t;
constexpr Word hresultRva = 0x3a464;
constexpr Word driverRva = 0x3a478;
constexpr Word drawRva = 0x3a480;
constexpr Word deviceRva = 0x3a488;
constexpr Word windowRva = 0x3a49c;
constexpr Word memoryLength = windowRva + sizeof(Word) - hresultRva;
constexpr Word formatRva = 0x34490;
constexpr Word formatStride = 0x44;
constexpr Word vtableRva = 0x315e0;
constexpr Word vtableTag = 0x100315e0;
constexpr Word sleepRva = 0x31064;
constexpr Word clientToScreenRva = 0x3113c;
constexpr Word clientRectRva = 0x31144;
constexpr Word rendererBytes = 0x8cc;
constexpr Word driverBytes = 0x520;
constexpr Word rendererTag = 0x00a00000;
constexpr Word driverTag = 0x00b00000;
constexpr Word packetTag = 0x00c00000;
constexpr Word stackTag = 0x00d00000;
constexpr Word stackWindow = 0x1000;
constexpr Word callLimit = 12;
constexpr Word rowWords = 34;
constexpr Word worldWord = 0x7f0 / 4;
constexpr Word innerWord = 0x840 / 4;

struct alignas(16) Packet {
    Word rva, edx, args[4], eax, control, status, tags;
    Word hresult, driverPtr, draw, device, window, calls, formats[9];
    Word writes, client[4], origin[2], replies[callLimit], st[20], fill[26], buffer[38];
    Word renderer[rendererBytes / 4], driver[driverBytes / 4], guid[4], pad;
    Word log[callLimit][rowWords];
};
static_assert(sizeof(Packet) == 1432 * sizeof(Word) && offsetof(Packet, formats) == 16 * sizeof(Word) &&
    offsetof(Packet, writes) == 25 * sizeof(Word) && offsetof(Packet, replies) == 32 * sizeof(Word) &&
    offsetof(Packet, st) == 44 * sizeof(Word) && offsetof(Packet, fill) == 64 * sizeof(Word) &&
    offsetof(Packet, buffer) == 90 * sizeof(Word) && offsetof(Packet, renderer) == 128 * sizeof(Word) &&
    offsetof(Packet, driver) == 691 * sizeof(Word) && offsetof(Packet, guid) == 1019 * sizeof(Word) &&
    offsetof(Packet, log) == 1024 * sizeof(Word));

enum Kind : Word { fastcall, stdcall, direct };
enum EdxUse : Word { unused, raw, pointer };
constexpr Word noSlot = ~Word{0};

// `bytes[i]` != 0 marks a pointer argument of that size; `required` and
// `outputs` are bit masks over args (outputs are reported as tags afterwards).
struct Method {
    Word rva, slot, kind, count, edx, edxBytes, edxRequired, bytes[4], required, outputs;
};

constexpr Method methods[] = {
    {0x7db0, 0x00, fastcall, 1, raw, 0, 0, {4}, 1, 1},
    {0x7020, 0x14, fastcall, 0, raw},
    {0x73f0, 0x1c, fastcall, 0, pointer, 100, 1},
    {0x7ca0, 0x28, fastcall, 0, pointer, 16, 0},
    {0x6d00, 0x2c, fastcall, 0, unused},
    {0x6f70, 0x30, fastcall, 0, unused},
    {0x6fc0, 0x34, fastcall, 0, unused},
    {0x7d40, 0x40, stdcall, 2, unused, 0, 0, {4, 4}, 3, 3},
    {0x7d60, 0x44, stdcall, 0, unused},
    {0x8aa0, 0x4c, fastcall, 1, raw, 0, 0, {16}},
    {0x6e50, 0x50, fastcall, 0, unused},
    {0x6e80, 0x54, fastcall, 1, pointer, 16, 0},
    {0x7fb0, 0x5c, stdcall, 4, unused, 0, 0, {4, 4, 4, 4}},
    {0x8090, 0x60, stdcall, 1, unused, 0, 0, {64}},
    {0x8940, 0x7c, fastcall, 0, raw},
    {0x8a70, 0x80, fastcall, 1, raw, 0, 0, {16}},
    {0x8ad0, 0x88, fastcall, 0, unused},
    {0x8ae0, 0x8c, fastcall, 0, raw},
    {0x8b20, 0x90, fastcall, 1, raw},
    {0x8b50, 0x94, stdcall, 2, unused, 0, 0, {0, 104}},
    {0x8b80, 0x98, stdcall, 2, unused, 0, 0, {0, 104}},
    {0x8bb0, 0x9c, fastcall, 0, pointer, 68, 0},
    {0x8bd0, 0xa0, fastcall, 0, pointer, 68, 0},
    {0x54b0, noSlot, direct, 0, unused},
};

struct Fake {
    void** vtable;
    Word handle;
};

struct Context {
    Packet* p;
    Word base, renderer, driver, espAtCall;
    Fake draw, device, primary;
    bool overflow;
};

thread_local Context* active;

Word address(const void* pointer) { return reinterpret_cast<Word>(pointer); }

Word report(Word v)
{
    const auto& c = *active;
    if (v - c.renderer < rendererBytes) return rendererTag + (v - c.renderer);
    if (v - c.driver < driverBytes + 16) return driverTag + (v - c.driver);
    if (v - address(c.p) < sizeof(Packet)) return packetTag | (v - address(c.p));
    if (v && c.espAtCall - v <= stackWindow && v < c.espAtCall) return stackTag | (c.espAtCall - v);
    if (v == c.base + vtableRva) return vtableTag;
    if (v && v == address(&c.draw)) return c.draw.handle;
    if (v && v == address(&c.device)) return c.device.handle;
    if (v && v == address(&c.primary)) return c.primary.handle;
    return v;
}

Word report(const void* pointer) { return report(address(pointer)); }

// Tag -> address of `bytes` readable bytes inside the renderer, driver or packet.
bool decode(const Packet& p, Word tag, Word bytes, Word& real)
{
    struct Range { Word tag, size, base; };
    const Range ranges[] = {
        {rendererTag, rendererBytes, address(p.renderer)},
        {driverTag, driverBytes + 16, address(p.driver)},
        {packetTag, sizeof(Packet), address(&p)},
    };
    if (!tag) {
        real = 0;
        return true;
    }
    for (const auto& r : ranges) {
        const Word k = tag - r.tag;
        if (k >= r.size) continue;
        if (k % 4 || bytes > r.size - k) return false;
        real = r.base + k;
        return true;
    }
    return false;
}

struct Row {
    Word* data;
    Word reply;
    bool writes;
};

Row record(Word handle, Word offset, Word a0 = 0, Word a1 = 0, Word a2 = 0, Word a3 = 0, Word a4 = 0,
    Word a5 = 0)
{
    auto& c = *active;
    auto& p = *c.p;
    const Word i = p.calls++;
    if (i >= callLimit) {
        c.overflow = true;
        return {nullptr, 0, false};
    }
    Word* r = p.log[i];
    const Word head[] = {handle, offset, a0, a1, a2, a3, a4, a5};
    std::memcpy(r, head, sizeof(head));
    return {r + _countof(head), p.replies[i], (p.writes >> i & 1) != 0};
}

void copyIn(Word* data, const Word* source, Word words)
{
    if (data && source) std::memcpy(data, source, words * sizeof(Word));
}

void copyOut(const Row& r, Word* target, Word words)
{
    if (r.writes && target) std::memcpy(target, active->p->fill, words * sizeof(Word));
}

// IDirectDraw7
Word __stdcall flipToGdi(Fake* self) { return record(self->handle, 0x28).reply; }
Word __stdcall restoreAll(Fake* self) { return record(self->handle, 0x64).reply; }

// IDirectDrawSurface7
Word __stdcall blt(Fake* self, Word* dst, Word src, Word* srcRect, Word flags, Word* fx)
{
    auto r = record(self->handle, 0x14, report(dst), src, report(srcRect), flags, report(fx));
    copyIn(r.data, dst, 4);
    copyIn(r.data ? r.data + 4 : nullptr, srcRect, 4);
    return r.reply;
}
Word __stdcall bltFast(Fake* self, Word x, Word y, Word src, Word* rect, Word trans)
{
    auto r = record(self->handle, 0x1c, x, y, src, report(rect), trans);
    copyIn(r.data, rect, 4);
    return r.reply;
}
Word __stdcall flip(Fake* self, Word target, Word flags)
{
    return record(self->handle, 0x2c, report(target), flags).reply;
}
Word __stdcall flipStatus(Fake* self, Word flags) { return record(self->handle, 0x48, flags).reply; }
Word __stdcall isLost(Fake* self) { return record(self->handle, 0x60).reply; }

// IDirect3DDevice7
Word __stdcall beginScene(Fake* self) { return record(self->handle, 0x14).reply; }
Word __stdcall endScene(Fake* self) { return record(self->handle, 0x18).reply; }
Word __stdcall clear(Fake* self, Word count, Word* rects, Word flags, Word color, Word z, Word stencil)
{
    auto r = record(self->handle, 0x28, count, report(rects), flags, color, z, stencil);
    copyIn(r.data, rects, 4);
    return r.reply;
}
Word __stdcall setTransform(Fake* self, Word kind, Word* matrix)
{
    auto r = record(self->handle, 0x2c, kind, report(matrix));
    copyIn(r.data, matrix, 16);
    return r.reply;
}
Word __stdcall setMaterial(Fake* self, Word* material)
{
    auto r = record(self->handle, 0x40, report(material));
    copyIn(r.data, material, 17);
    return r.reply;
}
Word __stdcall getMaterial(Fake* self, Word* material)
{
    auto r = record(self->handle, 0x44, report(material));
    copyOut(r, material, 17);
    return r.reply;
}
Word __stdcall setLight(Fake* self, Word index, Word* light)
{
    auto r = record(self->handle, 0x48, index, report(light));
    copyIn(r.data, light, 26);
    return r.reply;
}
Word __stdcall getLight(Fake* self, Word index, Word* light)
{
    auto r = record(self->handle, 0x4c, index, report(light));
    copyOut(r, light, 26);
    return r.reply;
}
Word __stdcall lightEnable(Fake* self, Word index, Word enable)
{
    return record(self->handle, 0xb0, index, enable).reply;
}
Word __stdcall getLightEnable(Fake* self, Word index, Word* enable)
{
    auto r = record(self->handle, 0xb4, index, report(enable));
    copyOut(r, enable, 1);
    return r.reply;
}
Word __stdcall setClipPlane(Fake* self, Word index, Word* plane)
{
    auto r = record(self->handle, 0xb8, index, report(plane));
    copyIn(r.data, plane, 4);
    return r.reply;
}
Word __stdcall getClipPlane(Fake* self, Word index, Word* plane)
{
    auto r = record(self->handle, 0xbc, index, report(plane));
    copyOut(r, plane, 4);
    return r.reply;
}

// Imports. GetClientRect and ClientToScreen always write, so no stack
// garbage reaches the result.
Word __stdcall sleep(Word ms) { return record(0, sleepRva, ms).reply; }
Word __stdcall clientRect(Word window, Word* rect)
{
    auto r = record(0, clientRectRva, window, report(rect));
    std::memcpy(rect, active->p->client, sizeof(active->p->client));
    return r.reply;
}
Word __stdcall clientToScreen(Word window, Word* point)
{
    auto r = record(0, clientToScreenRva, window, report(point));
    copyIn(r.data, point, 2);
    point[0] += active->p->origin[0];
    point[1] += active->p->origin[1];
    return r.reply;
}

const Method* find(Word rva)
{
    for (const auto& m : methods)
        if (m.rva == rva) return &m;
    return nullptr;
}

bool valid(const Method& m, const Packet& p)
{
    if (p.calls || p.pad || (p.control & 0xffff0000) || (p.control & 0xe0c0) != 0x40
        || (p.status & 0xffff8080) || (p.tags & 0xffff0000)
        || (p.driverPtr && p.driverPtr != driverTag) || p.renderer[0] != vtableTag)
        return false;
    for (Word i = 0; i < callLimit; ++i)
        for (Word j = 0; j < rowWords; ++j)
            if (p.log[i][j]) return false;
    Word real;
    if (m.edx == unused && p.edx) return false;
    if (m.edx == pointer && (!decode(p, p.edx, m.edxBytes, real) || (m.edxRequired && !p.edx))) return false;
    for (Word i = 0; i < 4; ++i) {
        if (i >= m.count) {
            if (p.args[i]) return false;
        } else if (m.bytes[i]) {
            if (!decode(p, p.args[i], m.bytes[i], real) || ((m.required >> i & 1) && !p.args[i])) return false;
        }
    }
    // Table reads without a bound: keep them inside the object.
    if (m.rva == 0x7020 && 0xf8 + p.edx * 4 >= rendererBytes) return false;
    if (m.rva == 0x8940 && 0x80 + p.edx * 4 >= rendererBytes) return false;
    if (m.rva == 0x8090 && p.args[0]) {
        const Word k = p.renderer[worldWord] - rendererTag;
        if (k >= rendererBytes || k % 4 || 0x40 > rendererBytes - k) return false;
    }
    // REPE CMPSD reads 16 bytes through record word 5.
    if (m.rva == 0x54b0 || (m.rva == 0x7fb0 && p.args[3])) {
        if (!decode(p, p.driver[5], 16, real) || !real) return false;
    }
    return true;
}

// ECX/EDX as given; stdcall and fastcall slots are entered as
// `mov eax,[ecx]; call [eax+slot]`, 0x54b0 directly with EAX = 0. The dword
// at [ESP-0x18] is zeroed before the CALL (0x6d00 reads its high half).
__declspec(noinline) Word callMethod(void* target, Word slot, Word ecxValue, Word edxValue,
    const Word* stack, Word count, FLOATING_SAVE_AREA* fp, Word* espAtCall, Word* moved)
{
    Word result, delta;
    uint16_t gameControl = 0x007f;
    __asm {
        mov esi, esp
        mov edi, stack
        mov ecx, count
    push_next:
        test ecx, ecx
        jz pushed
        dec ecx
        push dword ptr [edi + ecx*4]
        jmp push_next
    pushed:
        mov eax, espAtCall
        mov [eax], esp
        mov dword ptr [esp - 0x18], 0
        mov ebx, slot
        mov ecx, ecxValue
        mov edx, edxValue
        mov eax, fp
        frstor [eax]
        cmp ebx, -1
        je call_direct
        mov eax, [ecx]
        call dword ptr [eax + ebx]
        jmp returned
    call_direct:
        xor eax, eax
        call target
    returned:
        mov edx, esp
        mov esp, esi
        sub edx, esi
        mov delta, edx
        mov result, eax
        mov eax, fp
        fnsave [eax]
        fldcw gameControl
    }
    *moved = delta;
    return result;
}

Status guardedCall(void* target, Word slot, Word ecxValue, Word edxValue, const Word* stack, Word count,
    FLOATING_SAVE_AREA* fp, Word* espAtCall, Word& eax)
{
    Word moved = 0;
    __try {
        eax = callMethod(target, slot, ecxValue, edxValue, stack, count, fp, espAtCall, &moved);
    } __except (GetExceptionCode() == EXCEPTION_ACCESS_VIOLATION ? EXCEPTION_EXECUTE_HANDLER
            : EXCEPTION_CONTINUE_SEARCH) {
        return Status::invalidEntry;
    }
    return moved ? Status::invalidEntry : Status::success;
}

Status invoke(void* entry, BYTE* memory, BYTE* bytes, Word& value)
{
    Packet p;
    std::memcpy(&p, bytes, sizeof(p));
    BYTE* base = memory - hresultRva;
    const Word rva = address(entry) - address(base);
    const Method* m = find(rva);
    if (!m || rva != p.rva) return Status::invalidEntry;
    if (m->slot != noSlot
        && reinterpret_cast<Word*>(base + vtableRva)[m->slot / sizeof(Word)] != address(entry))
        return Status::invalidEntry;
    if (!valid(*m, p)) return Status::invalidPacket;

    void* drawVtable[0x64 / sizeof(Word) + 1] = {};
    drawVtable[0x28 / 4] = reinterpret_cast<void*>(&flipToGdi);
    drawVtable[0x64 / 4] = reinterpret_cast<void*>(&restoreAll);
    void* surfaceVtable[0x60 / sizeof(Word) + 1] = {};
    surfaceVtable[0x14 / 4] = reinterpret_cast<void*>(&blt);
    surfaceVtable[0x1c / 4] = reinterpret_cast<void*>(&bltFast);
    surfaceVtable[0x2c / 4] = reinterpret_cast<void*>(&flip);
    surfaceVtable[0x48 / 4] = reinterpret_cast<void*>(&flipStatus);
    surfaceVtable[0x60 / 4] = reinterpret_cast<void*>(&isLost);
    void* deviceVtable[0xbc / sizeof(Word) + 1] = {};
    deviceVtable[0x14 / 4] = reinterpret_cast<void*>(&beginScene);
    deviceVtable[0x18 / 4] = reinterpret_cast<void*>(&endScene);
    deviceVtable[0x28 / 4] = reinterpret_cast<void*>(&clear);
    deviceVtable[0x2c / 4] = reinterpret_cast<void*>(&setTransform);
    deviceVtable[0x40 / 4] = reinterpret_cast<void*>(&setMaterial);
    deviceVtable[0x44 / 4] = reinterpret_cast<void*>(&getMaterial);
    deviceVtable[0x48 / 4] = reinterpret_cast<void*>(&setLight);
    deviceVtable[0x4c / 4] = reinterpret_cast<void*>(&getLight);
    deviceVtable[0xb0 / 4] = reinterpret_cast<void*>(&lightEnable);
    deviceVtable[0xb4 / 4] = reinterpret_cast<void*>(&getLightEnable);
    deviceVtable[0xb8 / 4] = reinterpret_cast<void*>(&setClipPlane);
    deviceVtable[0xbc / 4] = reinterpret_cast<void*>(&getClipPlane);

    Context c = {};
    c.p = &p;
    c.base = address(base);
    c.renderer = address(p.renderer);
    c.driver = address(p.driver);
    c.draw = {drawVtable, p.draw};
    c.device = {deviceVtable, p.device};
    c.primary = {surfaceVtable, p.renderer[3]};

    // Arguments as the original receives them.
    Word stack[5] = {}, count = 0, ecxValue = c.renderer, edxValue = 0;
    if (m->kind == stdcall) stack[count++] = c.renderer;
    if (m->kind == direct) ecxValue = c.driver;
    Word outputs[4] = {}, outputCount = 0;
    for (Word i = 0; i < m->count; ++i) {
        Word arg = p.args[i];
        if (m->bytes[i]) decode(p, arg, m->bytes[i], arg);
        if (m->outputs >> i & 1) outputs[outputCount++] = arg;
        stack[count++] = arg;
    }
    if (m->edx == raw) edxValue = p.edx;
    if (m->edx == pointer) decode(p, p.edx, m->edxBytes, edxValue);

    // In-object pointers and handles in tag form become real addresses.
    const Word savedWorld = p.renderer[worldWord], savedInner = p.renderer[innerWord];
    const Word savedGuid = p.driver[5];
    Word real;
    p.renderer[0] = c.base + vtableRva;
    if (p.renderer[3]) p.renderer[3] = address(&c.primary);
    if (savedWorld - rendererTag < rendererBytes) p.renderer[worldWord] = c.renderer + savedWorld - rendererTag;
    if (savedInner - rendererTag < rendererBytes) p.renderer[innerWord] = c.renderer + savedInner - rendererTag;
    if (decode(p, savedGuid, 16, real) && real) p.driver[5] = real;

    FLOATING_SAVE_AREA fp = {};
    fp.ControlWord = p.control;
    fp.StatusWord = p.status;
    fp.TagWord = p.tags;
    std::memcpy(fp.RegisterArea, p.st, sizeof(p.st));

    auto global = [&](Word rva) -> Word& { return *reinterpret_cast<Word*>(base + rva); };
    auto format = [&](Word i) -> Word& { return global(formatRva + formatStride * i); };
    const Word savedGlobals[] = {global(hresultRva), global(driverRva), global(drawRva), global(deviceRva),
        global(windowRva)};
    Word savedFormats[9];
    for (Word i = 0; i < 9; ++i) savedFormats[i] = format(i);

    auto imports = reinterpret_cast<Word*>(base + sleepRva);
    const Word slots[] = {0, (clientRectRva - sleepRva) / 4, (clientToScreenRva - sleepRva) / 4};
    const Word hooks[] = {reinterpret_cast<Word>(&sleep), reinterpret_cast<Word>(&clientRect),
        reinterpret_cast<Word>(&clientToScreen)};
    Word oldImports[3] = {};
    const Word importBytes = clientRectRva + sizeof(Word) - sleepRva;
    DWORD protection, discarded;
    if (!VirtualProtect(imports, importBytes, PAGE_READWRITE, &protection))
        return Status::importProtectionChangeFailed;

    Status status = Status::success;
    Word eax = 0;
    BOOL restored = FALSE;
    auto* savedActive = active;
    __try {
        active = &c;
        for (Word i = 0; i < 3; ++i) {
            oldImports[i] = imports[slots[i]];
            imports[slots[i]] = hooks[i];
        }
        global(hresultRva) = p.hresult;
        global(driverRva) = p.driverPtr ? c.driver : 0;
        global(drawRva) = p.draw ? address(&c.draw) : 0;
        global(deviceRva) = p.device ? address(&c.device) : 0;
        global(windowRva) = p.window;
        for (Word i = 0; i < 9; ++i) format(i) = p.formats[i];

        void* target = m->slot == noSlot ? entry : nullptr;
        status = guardedCall(target, m->slot, ecxValue, edxValue, stack, count, &fp, &c.espAtCall, eax);

        p.hresult = global(hresultRva);
        p.driverPtr = report(global(driverRva));
        p.draw = report(global(drawRva));
        p.device = report(global(deviceRva));
        p.window = global(windowRva);
        for (Word i = 0; i < 9; ++i) p.formats[i] = format(i);
        p.eax = report(eax);
        for (Word i = 0; i < outputCount; ++i) {
            auto& word = *reinterpret_cast<Word*>(outputs[i]);
            word = report(word);
        }
        p.renderer[0] = report(p.renderer[0]);
        p.renderer[3] = report(p.renderer[3]);
        const Word inObject[] = {worldWord, innerWord};
        for (Word i : inObject)
            if (p.renderer[i] - c.renderer < rendererBytes) p.renderer[i] = report(p.renderer[i]);
        p.driver[5] = savedGuid;
    } __finally {
        for (Word i = 0; i < 3; ++i)
            if (imports[slots[i]] == hooks[i]) imports[slots[i]] = oldImports[i];
        restored = VirtualProtect(imports, importBytes, protection, &discarded);
        global(hresultRva) = savedGlobals[0];
        global(driverRva) = savedGlobals[1];
        global(drawRva) = savedGlobals[2];
        global(deviceRva) = savedGlobals[3];
        global(windowRva) = savedGlobals[4];
        for (Word i = 0; i < 9; ++i) format(i) = savedFormats[i];
        active = savedActive;
    }
    if (status != Status::success) return status;
    if (!restored) return Status::importProtectionRestoreFailed;
    if (c.overflow) return Status::invalidPacket;

    p.control = fp.ControlWord & 0xffff;
    p.status = fp.StatusWord & 0xffff;
    p.tags = fp.TagWord & 0xffff;
    std::memcpy(p.st, fp.RegisterArea, sizeof(p.st));
    value = p.eax;
    std::memcpy(bytes, &p, sizeof(p));
    return Status::success;
}

} // namespace ngiRender
