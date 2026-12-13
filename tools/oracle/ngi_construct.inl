// Ngi32.dll renderer creation, construction and release called one function
// at a time: the registry read 0x2b70, the aligned block 0x2a10 / 0x2b50,
// niGetD3DDriverAmount 0x4b60, the DirectDrawEnumerateExA callback 0x4c70,
// niCreate3DRender 0x5660, the constructor 0x5e10 and its steps 0x6620,
// 0x8c50, 0x8e70, 0x9010, 0x6940, 0x6be0, Release 0x7d80, the destructor
// body 0x6580 and the device teardown 0x9160; the pixel copiers 0xf730,
// 0xf800, 0xf8c0; the palette object's constructor 0x113a0, AddRef 0x11410,
// Release 0x11430, QueryInterface 0x114a0 and GetEntries 0x114e0, ngiFree
// 0x19e80 and the renderer's CreatePalette 0x7f50; the texture objects:
// the converter choice 0xf620, the mip upload 0xf9b0, the surface builder
// 0xfb30, the constructors 0xf3d0, 0xf480, 0x10310, the destructor body
// 0xf510, the deleting destructors 0xf460, 0x103b0, Release 0x10120 and
// the renderer's CreateTexture 0x7e10 and CreateLockable 0x7e50; the
// renderer's SetView 0x7170 and the camera basis 0x9500; the vertex buffer
// object: the renderer's CreateVertexBuffer 0x7c00, the constructor 0x11500,
// the D3D buffer 0x11680, Release 0x11550, QueryInterface 0x115c0, Lock
// 0x11600, Unlock 0x11630, GetDesc 0x11640 and the drop 0x11660; the
// renderer's draw slot +0x48 0x7470; the font object: the renderer's
// CreateFont 0x7dd0, the constructor 0x10c10, slot +0x08 0x10cc0 and
// Release 0x10d80; the
// resource files: niOpenResFile 0x11a70, niOpenResFileEx 0x11a80, the
// library constructor 0x11d80, Release 0x12060, QueryInterface 0x120f0,
// the slots 0x11e60, 0x11f50, 0x11f80, 0x11f20, 0x11fc0, the sweep
// 0x119f0, niGetResPath 0x11700, the path object's SetPaths 0x11800,
// Resolve 0x118d0, Release 0x11770, AddRef 0xdac0, QueryInterface 0x117e0
// and the sweep 0x11750. The
// memory RVA is .data 0x3a058, the start of the dispatch table; the DLL
// must sit at its preferred base 0x10000000, so image VAs need no
// translation.
//
// Every outside call goes to a fake that appends one log row and answers
// from the packet's script:
// - DirectDraw 7, Direct3D 7, device, surface, clipper, texture and vertex
//   buffer objects and a renderer stand-in live at fixed addresses, kind k
//   object i at 0x3f000000 + k * 0x100 + i * 0x10 (kinds 1..8 in that
//   order, 9 IDirectDrawPalette); their first dword is a vtable of logging
//   thunks. Surface Lock answers {lpSurface, lPitch} into the description
//   (an arena address, where the caller writes the texels); a third answer
//   word, the rows, makes the next Unlock of that surface log the lPitch *
//   rows bytes at lpSurface as its payload, so each level's texels are in
//   the log even when a later level overwrites them. Vertex buffer Lock
//   writes the scripted data word, if any; CreateVertexBuffer logs the four
//   D3DVERTEXBUFFERDESC words as its payload; DrawIndexedPrimitiveVB logs
//   the 16-bit indices (index count * 2 bytes rounded up to dwords, from an
//   arena address) as its payload. The renderer stand-in has slot 0
//   (__fastcall ECX this, EDX id, one stack word, the shape of 0x7db0), for
//   the forwarding of 0x114a0, and slot +0x10 (__fastcall ECX this, EDX
//   caps out, one stack word fvf out, the shape of GetDesc 0x11640, writing
//   the scripted {caps, fvf}), for the call of 0x7470 through a vertex
//   buffer vtable that is not 0x10031894. Objects 8.. of a
//   kind are handed out in order when a call creates one and the script
//   names none.
// - DirectDrawCreateEx, DirectDrawEnumerateA and DirectDrawEnumerateExA are
//   the .data words 0x3a370, 0x3a374, 0x3a378: a non-zero packet word
//   installs the fake and comes back unchanged.
// - Win32 imports through their IAT slots; CRT _malloc 0x2a795, free
//   0x2a847, operator new 0x2a8b0 and operator delete 0x2a78a, and for
//   0x2a10 the engine calls 0x4990, 0xc1e0, 0x49d0, 0x119f0, 0x11750 of its
//   error exit, and rsLoad 0x19900, rsLoadFast 0x19880, rsGetPackMethod
//   0x19db0 (logged with their arguments as they are, answered with the
//   scripted reply) and rsGetInfo 0x19d60 (its out pointer logged as 1,
//   the scripted words copied to it), by a JMP at their entry.
//   ExitProcess returns to the harness (longjmp) with `exited` set.
//   ReadFile logs the lpNumberOfBytesRead word before the call as its
//   payload and answers {bytes read, buffer words...}; GetFileAttributesA
//   logs the name as its payload.
// An access violation in the image ends the call with `fault` = its RVA.
// Every byte, slot and .data word is restored after the call, the CRT
// errno and _doserrno (.data 0x3e0d4, 0x3e0d8) that _access 0x2a9be sets
// included; they are not in the packet.
//
// Packet, 46336 little-endian words (word index: field):
//   0      rva       function RVA, must equal the entry
//   1, 2   ecx, edx  in
//   3..10  args      stack arguments, args[0] first
//   11     eax       out
//   12     fault     out: RVA of the faulting instruction, 0 = none
//   13..35 x87       in/out control (cw & 0xe0c0 == 0x40), status, tags,
//                    register image (FNSAVE order)
//   36     mxcsr     in/out
//   37     calls     out: log rows
//   38     logUsed   out: log words
//   39     arena     must be 0x3e000000
//   40     dump      1 = copy the image's .data ranges out, call nothing
//   41     exited    out: 1 after ExitProcess
//   42     exitCode  out: its argument
//   43, 44           in/out .data 0x3a668 (resource path), 0x3a66c (libraries)
//   45..63 pad       must be 0
//   64..337          in/out .data 0x3a058..0x3a4a0
//   338, 339         in/out .data 0x34470 (selected), 0x340ec (UseFirstCard)
//   340..492         in/out .data 0x34478 texture formats
//   493..2692        in/out .data 0x347d0 technique record lists
//   2693..2912       in/out .data 0x36a30 technique descriptors
//   2913..2948       in/out .data 0x36da0 filter rows
//   2949..3108 rs    GetRenderState answer by state
//   3109..3308 tss   GetTextureStageState answer [stage * 25 + kind]
//   3309..3313       bit set: GetRenderState of that state fails, no write
//   3314..3320       bit set: GetTextureStageState [stage * 25 + kind] fails
//   3321..3327 pad   must be 0
//   3328..5375 script entries {key, occurrence (~0 = any), reply, n, out[n]}
//   5376..13567      in/out arena 0x3e000000..0x3e008000
//   13568..46335 log rows {key, this, a0..a6, n, payload[n]}; in: all 0
//
// DirectDrawCreateEx logs its GUID pointer as it is (a record word, the
// enumeration GUID at 0x3f000f00 or 0).
// Row keys: kind * 0x1000 + vtable offset for the objects, the IAT RVA for
// imports, the .data RVA for the DirectDraw entry points, the RVA for the
// CRT and engine functions. Pointer arguments are logged as 1 (0 for NULL)
// and the data they point to goes in the payload; code VAs, handles and
// arena addresses are logged as they are.
namespace ngiConstruct {

using Word = uint32_t;
constexpr Word anchorRva = 0x3a058;
constexpr Word dataWords = (0x3a4a0 - anchorRva) / 4;
constexpr Word memoryLength = 0x3a4a0 - anchorRva;
constexpr Word imageVa = 0x10000000;
constexpr Word imageBytes = 0x43000;
constexpr Word arenaBase = 0x3e000000;
constexpr Word arenaBytes = 0x8000;
constexpr Word objectBase = 0x3f000000;
constexpr Word objectBytes = 0x1000;
constexpr Word guidAddress = objectBase + 0xf00;
constexpr Word kindCount = 10;
constexpr Word objectSlots = 16;
constexpr Word firstCreated = 8;
constexpr Word scriptLimit = 2048;
constexpr Word logLimit = 32768;
constexpr Word header = 10;
constexpr Word vtableSlots = 48;
constexpr Word failed = 0x8876086c; // D3DERR_INVALIDCALL from the state tables

struct alignas(16) Packet {
    Word rva, ecx, edx, args[8], eax, fault, control, status, tags, st[20], mxcsr;
    Word calls, logUsed, arena, dump, exited, exitCode, resFiles[2], pad0[19];
    Word data[dataWords], selected, useFirst, formats[153], lists[2200], descriptors[220], filters[36];
    Word rs[160], tss[200], rsFail[5], tssFail[7], pad1[7];
    Word script[scriptLimit];
    Word memory[arenaBytes / 4];
    Word log[logLimit];
};
static_assert(sizeof(Packet) == 46336 * sizeof(Word) && offsetof(Packet, calls) == 37 * sizeof(Word)
    && offsetof(Packet, resFiles) == 43 * sizeof(Word) && offsetof(Packet, data) == 64 * sizeof(Word) && offsetof(Packet, formats) == 340 * sizeof(Word)
    && offsetof(Packet, rs) == 2949 * sizeof(Word) && offsetof(Packet, script) == 3328 * sizeof(Word)
    && offsetof(Packet, memory) == 5376 * sizeof(Word) && offsetof(Packet, log) == 13568 * sizeof(Word));

// .data ranges carried by the packet: RVA, packet word, words.
struct Range {
    Word rva, at, words;
};
constexpr Range ranges[] = {{0x3a058, 64, dataWords}, {0x34470, 338, 1}, {0x340ec, 339, 1},
    {0x34478, 340, 153}, {0x347d0, 493, 2200}, {0x36a30, 2693, 220}, {0x36da0, 2913, 36}, {0x3a668, 43, 2}};
constexpr Word savedWords = dataWords + 2 + 153 + 2200 + 220 + 36 + 2;
// CRT errno and _doserrno: saved and restored, not carried.
constexpr Word errnoRva = 0x3e0d4, doserrnoRva = 0x3e0d8;

// Hook keys.
constexpr Word draw = 0x1000, d3d = 0x2000, device = 0x3000, surface = 0x4000, clipper = 0x5000,
               texture = 0x6000, buffer = 0x7000, renderer = 0x8000, palette = 0x9000;
constexpr Word createEx = 0x3a370, enumerateA = 0x3a374, enumerateEx = 0x3a378;
constexpr Word mallocRva = 0x2a795, freeRva = 0x2a847, newRva = 0x2a8b0, deleteRva = 0x2a78a,
               rsLoadRva = 0x19900, rsLoadFastRva = 0x19880, rsInfoRva = 0x19d60, rsPackRva = 0x19db0;
constexpr Word regOpen = 0x31000, regQuery = 0x31004, regClose = 0x31008, deviceCaps = 0x31014,
               closeHandle = 0x31038, writeFile = 0x3103c, createFile = 0x31040, exitProcess = 0x31044,
               freeLibrary = 0x31048, badWrite = 0x31090, messageBox = 0x31140, clientRect = 0x31144,
               activeWindow = 0x31150, formatText = 0x31154, metrics = 0x31158, getDc = 0x3115c, releaseDc = 0x31160,
               unmapView = 0x3106c, mapView = 0x31070, createMapping = 0x31074, readFile = 0x31078,
               fileSize = 0x3107c, lastError = 0x31104, fileAttributes = 0x31108, timeGetTimeSlot = 0x31194;
constexpr Word stubRvas[] = {0x4990, 0xc1e0, 0x49d0, 0x119f0, 0x11750};

struct Method {
    Word rva, count, ecx, edx;
};
constexpr Method methods[] = {{0x2b70, 0, 1, 0}, {0x2a10, 0, 1, 1}, {0x2b50, 0, 1, 0}, {0x4b60, 1, 0, 0},
    {0x4c70, 5, 0, 0}, {0x5660, 5, 0, 0}, {0x5e10, 5, 1, 0}, {0x6620, 0, 1, 0}, {0x8c50, 0, 1, 0},
    {0x8e70, 0, 1, 0}, {0x9010, 0, 1, 0}, {0x6940, 0, 1, 0}, {0x6be0, 0, 1, 0}, {0x7d80, 0, 1, 0},
    {0x6580, 0, 1, 0}, {0x9160, 0, 1, 0}, {0xf730, 2, 1, 1}, {0xf800, 2, 1, 1}, {0xf8c0, 2, 1, 1},
    {0x113a0, 2, 1, 0}, {0x11410, 1, 0, 0}, {0x11430, 0, 1, 0}, {0x114a0, 1, 1, 1}, {0x114e0, 2, 0, 0},
    {0x19e80, 1, 0, 0}, {0x7f50, 3, 0, 0}, {0xf620, 1, 1, 0}, {0xf9b0, 2, 1, 0}, {0xfb30, 0, 1, 0},
    {0xf3d0, 5, 1, 0}, {0xf480, 4, 1, 0}, {0x10310, 4, 1, 0}, {0xf510, 0, 1, 0}, {0xf460, 1, 1, 0},
    {0x103b0, 1, 1, 0}, {0x10120, 0, 1, 0}, {0x7e10, 4, 0, 0}, {0x7e50, 4, 0, 0}, {0x7170, 1, 1, 1},
    {0x9500, 3, 1, 0}, {0x7c00, 4, 0, 0}, {0x11500, 4, 1, 0}, {0x11680, 0, 1, 0}, {0x11550, 0, 1, 0},
    {0x115c0, 1, 1, 1}, {0x11600, 0, 1, 1}, {0x11630, 0, 1, 0}, {0x11640, 1, 1, 1}, {0x11660, 0, 1, 0},
    {0x7470, 8, 0, 0}, {0x7dd0, 4, 0, 0}, {0x10c10, 4, 1, 0}, {0x10cc0, 3, 0, 0}, {0x10d80, 0, 1, 0}, {0x11a70, 1, 0, 0},
    {0x11a80, 2, 0, 0}, {0x11d80, 7, 1, 0}, {0x12060, 0, 1, 0}, {0x120f0, 1, 1, 1}, {0x11e60, 2, 0, 0},
    {0x11f50, 2, 0, 0}, {0x11f80, 3, 0, 0}, {0x11f20, 2, 0, 0}, {0x11fc0, 3, 0, 0}, {0x119f0, 0, 0, 0},
    {0x11700, 0, 0, 0}, {0x11800, 3, 0, 0}, {0x118d0, 2, 0, 0}, {0x11770, 0, 1, 0}, {0xdac0, 1, 0, 0},
    {0x117e0, 1, 1, 1}, {0x11750, 0, 0, 0}};

constexpr Word keyLimit = 128;

struct Context {
    Packet* p;
    Word base;
    bool bad;
    Word created[kindCount];
    Word keys[keyLimit], counts[keyLimit];
    // The memory each surface Lock handed out: surface, address, bytes.
    Word locked[objectSlots][3];
    jmp_buf jump;
};

thread_local Context* active;

Word address(const void* pointer) { return reinterpret_cast<Word>(pointer); }
Word* at(Word v) { return reinterpret_cast<Word*>(v); }
Word ptr(Word v) { return v ? 1 : 0; }

__declspec(noreturn) void fail()
{
    active->bad = true;
    longjmp(active->jump, 2);
}

// Script entry for the current call of `key`: the first entry for this
// occurrence or for every occurrence.
struct Answer {
    Word reply, n;
    const Word* out;
};

// Earlier calls of `key`, counting this one in.
Word occurrence(Word key)
{
    auto& c = *active;
    for (Word i = 0; i < keyLimit; ++i) {
        if (c.keys[i] == key) return c.counts[i]++;
        if (!c.keys[i]) {
            c.keys[i] = key;
            c.counts[i] = 1;
            return 0;
        }
    }
    fail();
}

Answer answer(Word key, Word occ)
{
    const auto& p = *active->p;
    for (Word i = 0; i + 4 <= scriptLimit;) {
        const Word* e = p.script + i;
        if (!e[0]) break;
        if (i + 4 + e[3] > scriptLimit) fail();
        if (e[0] == key && (e[1] == occ || e[1] == ~Word{0})) return {e[2], e[3], e + 4};
        i += 4 + e[3];
    }
    return {0, 0, nullptr};
}

// Appends a row; returns the index of its payload.
Word row(Word key, Word self, const Word* args, Word count, const Word* payload, Word n)
{
    auto& p = *active->p;
    if (count > 7 || p.logUsed + header + n > logLimit) fail();
    Word* r = p.log + p.logUsed;
    r[0] = key;
    r[1] = self;
    for (Word i = 0; i < count; ++i) r[2 + i] = args[i];
    r[header - 1] = n;
    for (Word i = 0; i < n; ++i) r[header + i] = payload ? payload[i] : 0;
    const Word payloadAt = p.logUsed + header;
    p.logUsed += header + n;
    ++p.calls;
    return payloadAt;
}

// A NUL-terminated string as words, NUL included, zero padded.
Word text(Word source, Word* out, Word limit)
{
    const char* s = reinterpret_cast<const char*>(source);
    Word n = 0;
    for (Word i = 0;; ++i) {
        if (i / 4 >= limit) fail();
        if (i % 4 == 0) out[n++] = 0;
        out[i / 4] |= Word(uint8_t(s[i])) << (i % 4 * 8);
        if (!s[i]) break;
    }
    return n;
}

Word create(Word kind)
{
    auto& c = *active;
    if (c.created[kind] >= objectSlots) fail();
    return objectBase + kind * 0x100 + c.created[kind]++ * 0x10;
}

Word made(const Answer& a, Word kind) { return a.n ? a.out[0] : create(kind); }

void copy(Word destination, const Word* source, Word words)
{
    std::memcpy(at(destination), source, words * sizeof(Word));
}

// Fills a CRT block like the debug heap and checks it lies in the arena.
Word block(Word size, Word value)
{
    if (!value) return 0;
    const Word words = (size + 3) / 4;
    if (size > arenaBytes || value % 4 || value < arenaBase || value - arenaBase > arenaBytes - words * 4) fail();
    for (Word k = 0; k < words; ++k) at(value)[k] = 0xbaadf00d;
    return value;
}

using ModeCallback = Word(__stdcall*)(Word, Word);
using DeviceCallback = Word(__stdcall*)(Word, Word, Word, Word);
using DriverCallbackEx = Word(__stdcall*)(Word, Word, Word, Word, Word);
using DriverCallback = Word(__stdcall*)(Word, Word, Word, Word);

// Calls `each` for the n / size items of the answer, stopping at a 0 return;
// stores the count offered in the first payload word.
template <typename F>
void offer(Word payloadAt, const Answer& a, Word size, F each)
{
    auto& p = *active->p;
    if (a.n % size) fail();
    Word offered = 0;
    for (Word k = 0; k < a.n / size; ++k) {
        ++offered;
        if (!each(a.out + k * size)) break;
    }
    p.log[payloadAt] = offered;
}

Word com(Word key, Word self, const Word* a)
{
    auto& c = *active;
    auto& p = *c.p;
    const Word occ = occurrence(key);
    const Answer e = answer(key, occ);
    Word payload[64] = {};
    switch (key) {
    case draw + 0x00: // QueryInterface(iid, out)
    {
        const Word args[] = {ptr(a[0]), ptr(a[1])};
        row(key, self, args, 2, at(a[0]), 4);
        *at(a[1]) = made(e, 2);
        return e.reply;
    }
    case draw + 0x08:
    case d3d + 0x08:
    case device + 0x08:
    case surface + 0x08:
    case clipper + 0x08:
    case buffer + 0x08: // Release()
    case buffer + 0x10: // Unlock()
    case palette + 0x08:
    case draw + 0x4c: // RestoreDisplayMode()
    case device + 0x58: // BeginStateBlock()
    case texture + 0x04: // texture Release (thiscall)
        row(key, self, nullptr, 0, nullptr, 0);
        return e.reply;
    case draw + 0x10: // CreateClipper(flags, out, outer)
    {
        const Word args[] = {a[0], ptr(a[1]), a[2]};
        row(key, self, args, 3, nullptr, 0);
        *at(a[1]) = made(e, 5);
        return e.reply;
    }
    case draw + 0x14: // CreatePalette(flags, entries, out, outer)
    {
        const Word args[] = {a[0], ptr(a[1]), ptr(a[2]), a[3]};
        row(key, self, args, 4, at(a[1]), 256);
        *at(a[2]) = made(e, 9);
        return e.reply;
    }
    case surface + 0x64: // Lock(rect, desc, flags, event)
    {
        const Word args[] = {ptr(a[0]), ptr(a[1]), a[2], a[3]};
        row(key, self, args, 4, at(a[1]), 31);
        // {lpSurface, lPitch} or {lpSurface, lPitch, rows}: lPitch * rows
        // bytes from lpSurface are what Unlock logs for this surface.
        if (e.n) {
            if (e.n != 2 && e.n != 3) fail();
            at(a[1])[0x24 / 4] = e.out[0];
            at(a[1])[0x10 / 4] = e.out[1];
        }
        const Word bytes = e.n == 3 ? e.out[1] * e.out[2] : 0;
        if (bytes && (bytes % 4 || e.out[0] % 4 || e.out[0] < arenaBase || bytes > arenaBytes ||
                         e.out[0] - arenaBase > arenaBytes - bytes))
            fail();
        Word slot = 0;
        while (slot < objectSlots && c.locked[slot][0] && c.locked[slot][0] != self) ++slot;
        if (slot == objectSlots) fail();
        c.locked[slot][0] = self;
        c.locked[slot][1] = bytes ? e.out[0] : 0;
        c.locked[slot][2] = bytes;
        return e.reply;
    }
    case surface + 0x80: // Unlock(rect): the locked bytes as the payload
    {
        const Word args[] = {ptr(a[0])};
        Word slot = 0;
        while (slot < objectSlots && c.locked[slot][0] != self) ++slot;
        if (slot == objectSlots || !c.locked[slot][2]) {
            row(key, self, args, 1, nullptr, 0);
        } else {
            row(key, self, args, 1, at(c.locked[slot][1]), c.locked[slot][2] / 4);
        }
        return e.reply;
    }
    case draw + 0x18: // CreateSurface(desc, out, outer)
    {
        const Word args[] = {ptr(a[0]), ptr(a[1]), a[2]};
        row(key, self, args, 3, at(a[0]), 31);
        *at(a[1]) = made(e, 4);
        return e.reply;
    }
    case draw + 0x20: // EnumDisplayModes(flags, desc, context, callback)
    {
        const Word args[] = {a[0], ptr(a[1]), a[2], a[3]};
        const Word at0 = row(key, self, args, 4, nullptr, 1);
        offer(at0, e, 31, [&](const Word* mode) {
            Word local[31];
            std::memcpy(local, mode, sizeof(local));
            return reinterpret_cast<ModeCallback>(a[3])(address(local), a[2]);
        });
        return e.reply;
    }
    case draw + 0x2c: // GetCaps(driver, hel)
    {
        const Word args[] = {ptr(a[0]), ptr(a[1])};
        payload[0] = a[0] ? *at(a[0]) : 0;
        payload[1] = a[1] ? *at(a[1]) : 0;
        row(key, self, args, 2, payload, 2);
        if (e.n) {
            if (e.n != 0x17c / 4) fail();
            if (a[0]) copy(a[0], e.out, e.n);
            if (a[1]) copy(a[1], e.out, e.n);
        }
        return e.reply;
    }
    case draw + 0x30: // GetDisplayMode(desc)
    case surface + 0x58: // GetSurfaceDesc(desc)
    {
        const Word args[] = {ptr(a[0])};
        row(key, self, args, 1, at(a[0]), 31);
        if (e.n) {
            if (e.n != 31) fail();
            copy(a[0], e.out, 31);
        }
        return e.reply;
    }
    case draw + 0x50: // SetCooperativeLevel(window, flags)
    case device + 0x20: // SetRenderTarget(surface, flags)
    case device + 0x50: // SetRenderState(state, value)
    case surface + 0x20: // DeleteAttachedSurface(flags, surface)
    case clipper + 0x20: // SetHWnd(flags, window)
        row(key, self, a, 2, nullptr, 0);
        return e.reply;
    case draw + 0x54: // SetDisplayMode(width, height, bpp, refresh, flags)
        row(key, self, a, 5, nullptr, 0);
        return e.reply;
    case device + 0x94: // SetTextureStageState(stage, kind, value)
        row(key, self, a, 3, nullptr, 0);
        return e.reply;
    case device + 0x7c: // DrawPrimitiveVB(primitive, buffer, start, count, flags)
        row(key, self, a, 5, nullptr, 0);
        return e.reply;
    case device + 0x80: // DrawIndexedPrimitiveVB(primitive, buffer, start, count, indices, index count, flags)
    {
        // The indices as they are (an arena address), the 16-bit indices
        // rounded up to dwords as the payload.
        if (a[5] > arenaBytes / 2) fail();
        const Word n = (a[5] * 2 + 3) / 4;
        if (n && (a[4] % 4 || a[4] < arenaBase || a[4] - arenaBase > arenaBytes - n * 4)) fail();
        row(key, self, a, 7, n ? at(a[4]) : nullptr, n);
        return e.reply;
    }
    case device + 0xa4: // DeleteStateBlock(handle)
    case surface + 0x0c: // AddAttachedSurface(surface)
    case surface + 0x70: // SetClipper(clipper)
    case surface + 0x7c: // SetPalette(palette)
        row(key, self, a, 1, nullptr, 0);
        return e.reply;
    case draw + 0x5c: // GetAvailableVidMem(caps, total, free)
    {
        const Word args[] = {ptr(a[0]), ptr(a[1]), ptr(a[2])};
        row(key, self, args, 3, at(a[0]), 4);
        if (e.n) {
            if (e.n != 2) fail();
            *at(a[1]) = e.out[0];
            *at(a[2]) = e.out[1];
        }
        return e.reply;
    }
    case draw + 0x6c: // GetDeviceIdentifier(ident, flags)
    {
        const Word args[] = {ptr(a[0]), a[1]};
        row(key, self, args, 2, nullptr, 0);
        if (e.n) {
            if (e.n != 0x430 / 4) fail();
            copy(a[0], e.out, e.n);
        }
        return e.reply;
    }
    case d3d + 0x0c: // EnumDevices(callback, context)
    {
        const Word at0 = row(key, self, a, 2, nullptr, 1);
        offer(at0, e, 91, [&](const Word* item) {
            Word strings[34] = {}, desc[59];
            std::memcpy(strings, item, 32 * sizeof(Word));
            std::memcpy(strings + 17, item + 16, 16 * sizeof(Word));
            std::memcpy(desc, item + 32, sizeof(desc));
            std::memset(strings + 16, 0, sizeof(Word));
            return reinterpret_cast<DeviceCallback>(a[0])(address(strings), address(strings + 17),
                address(desc), a[1]);
        });
        return e.reply;
    }
    case d3d + 0x10: // CreateDevice(guid, surface, out)
    {
        const Word args[] = {ptr(a[0]), a[1], ptr(a[2])};
        row(key, self, args, 3, at(a[0]), 4);
        *at(a[2]) = made(e, 3);
        return e.reply;
    }
    case d3d + 0x14: // CreateVertexBuffer(desc, out, flags): the 4 desc words
    {
        const Word args[] = {ptr(a[0]), ptr(a[1]), a[2]};
        row(key, self, args, 3, at(a[0]), 4);
        *at(a[1]) = made(e, 7);
        return e.reply;
    }
    case device + 0x1c: // GetDirect3D(out)
    {
        const Word args[] = {ptr(a[0])};
        row(key, self, args, 1, nullptr, 0);
        *at(a[0]) = made(e, 2);
        return e.reply;
    }
    case buffer + 0x0c: // Lock(flags, data, size): the data word from the script
    {
        const Word args[] = {a[0], ptr(a[1]), ptr(a[2])};
        row(key, self, args, 3, nullptr, 0);
        if (e.n) *at(a[1]) = e.out[0];
        return e.reply;
    }
    case d3d + 0x18: // EnumZBufferFormats(guid, callback, context)
    {
        const Word args[] = {ptr(a[0]), a[1], ptr(a[2])};
        std::memcpy(payload, at(a[0]), 4 * sizeof(Word));
        std::memcpy(payload + 4, at(a[2]), 8 * sizeof(Word));
        const Word at0 = row(key, self, args, 3, payload, 13) + 12;
        offer(at0, e, 8, [&](const Word* format) {
            Word local[8];
            std::memcpy(local, format, sizeof(local));
            return reinterpret_cast<ModeCallback>(a[1])(address(local), a[2]);
        });
        return e.reply;
    }
    case device + 0x10: // EnumTextureFormats(callback, context)
    {
        const Word at0 = row(key, self, a, 2, nullptr, 1);
        offer(at0, e, 8, [&](const Word* format) {
            Word local[8];
            std::memcpy(local, format, sizeof(local));
            return reinterpret_cast<ModeCallback>(a[0])(address(local), a[1]);
        });
        return e.reply;
    }
    case device + 0x2c: // SetTransform(kind, matrix)
    {
        const Word args[] = {a[0], ptr(a[1])};
        row(key, self, args, 2, at(a[1]), 16);
        return e.reply;
    }
    case device + 0x34: // SetViewport(viewport)
    {
        const Word args[] = {ptr(a[0])};
        row(key, self, args, 1, at(a[0]), 6);
        return e.reply;
    }
    case device + 0x54: // GetRenderState(state, out): the rs table
    {
        const Word args[] = {a[0], ptr(a[1])};
        row(key, self, args, 2, nullptr, 0);
        if (a[0] >= 160 || (p.rsFail[a[0] / 32] >> (a[0] % 32) & 1)) return failed;
        *at(a[1]) = p.rs[a[0]];
        return 0;
    }
    case device + 0x5c: // EndStateBlock(out)
    {
        const Word args[] = {ptr(a[0])};
        row(key, self, args, 1, nullptr, 0);
        *at(a[0]) = e.n ? e.out[0] : occ + 1;
        return e.reply;
    }
    case device + 0x90: // GetTextureStageState(stage, kind, out): the tss table
    {
        const Word args[] = {a[0], a[1], ptr(a[2])};
        row(key, self, args, 3, nullptr, 0);
        if (a[0] >= 8 || a[1] >= 25) return failed;
        const Word i = a[0] * 25 + a[1];
        if (p.tssFail[i / 32] >> (i % 32) & 1) return failed;
        *at(a[2]) = p.tss[i];
        return 0;
    }
    case device + 0x98: // ValidateDevice(passes)
    {
        const Word args[] = {ptr(a[0])};
        row(key, self, args, 1, nullptr, 0);
        *at(a[0]) = e.n ? e.out[0] : 1;
        return e.reply;
    }
    case surface + 0x30: // GetAttachedSurface(caps, out)
    {
        const Word args[] = {ptr(a[0]), ptr(a[1])};
        row(key, self, args, 2, at(a[0]), 4);
        *at(a[1]) = made(e, 4);
        return e.reply;
    }
    case createEx: // DirectDrawCreateEx(guid, out, iid, outer): the GUID pointer as is
    {
        const Word args[] = {a[0], ptr(a[1]), ptr(a[2]), a[3]};
        row(key, 0, args, 4, at(a[2]), 4);
        *at(a[1]) = made(e, 1);
        return e.reply;
    }
    case enumerateEx: // DirectDrawEnumerateExA(callback, context, flags)
    case enumerateA: // DirectDrawEnumerateA(callback, context)
    {
        const bool ex = key == enumerateEx;
        const Word at0 = row(key, 0, a, ex ? 3 : 2, nullptr, 1);
        offer(at0, e, ex ? 38 : 37, [&](const Word* item) {
            Word strings[34] = {};
            std::memcpy(strings, item + 5, 16 * sizeof(Word));
            std::memcpy(strings + 17, item + 21, 16 * sizeof(Word));
            copy(guidAddress, item + 1, 4);
            const Word guid = item[0] ? guidAddress : 0;
            if (ex)
                return reinterpret_cast<DriverCallbackEx>(a[0])(guid, address(strings), address(strings + 17),
                    a[1], item[37]);
            return reinterpret_cast<DriverCallback>(a[0])(guid, address(strings), address(strings + 17), a[1]);
        });
        return e.reply;
    }
    case regOpen: // RegOpenKeyExA(key, subkey, options, sam, out)
    {
        const Word args[] = {a[0], ptr(a[1]), a[2], a[3], ptr(a[4])};
        const Word n = text(a[1], payload, 64);
        row(key, 0, args, 5, payload, n);
        if (e.n) *at(a[4]) = e.out[0];
        return e.reply;
    }
    case regQuery: // RegQueryValueExA(key, name, reserved, type, data, size)
    {
        const Word args[] = {a[0], ptr(a[1]), a[2], ptr(a[3]), ptr(a[4]), ptr(a[5])};
        Word n = text(a[1], payload, 60);
        payload[n++] = *at(a[4]);
        payload[n++] = *at(a[5]);
        row(key, 0, args, 6, payload, n);
        if (e.n) {
            // {size after, bytes written, data}: at most 12 bytes, the
            // local and the two words above it.
            if (e.n < 2 || e.out[1] > 12 || e.n < 2 + (e.out[1] + 3) / 4) fail();
            std::memcpy(at(a[4]), e.out + 2, e.out[1]);
            *at(a[5]) = e.out[0];
        }
        return e.reply;
    }
    case regClose: // RegCloseKey(key)
    case freeLibrary:
    case closeHandle:
    case metrics:
    case getDc:
    case exitProcess:
        row(key, 0, a, 1, nullptr, 0);
        if (key == exitProcess) {
            p.exited = 1;
            p.exitCode = a[0];
            longjmp(c.jump, 1);
        }
        return e.reply;
    case deviceCaps:
    case releaseDc:
    case badWrite: // IsBadWritePtr(p, bytes): the pointer as it is
    case rsLoadRva: // rsLoad(library, flags)
    case rsPackRva: // rsGetPackMethod(library, index)
        row(key, 0, a, 2, nullptr, 0);
        return e.reply;
    case rsLoadFastRva: // rsLoadFast(library, index, flags)
        row(key, 0, a, 3, nullptr, 0);
        return e.reply;
    case rsInfoRva: // rsGetInfo(library, index, info)
    {
        const Word args[] = {a[0], a[1], ptr(a[2])};
        row(key, 0, args, 3, nullptr, 0);
        if (e.n) copy(a[2], e.out, e.n);
        return e.reply;
    }
    case renderer + 0x00: // renderer slot 0 (id, out): the out pointer as it is
        row(key, self, a, 2, nullptr, 0);
        return e.reply;
    case renderer + 0x10: // stand-in GetDesc (caps out, fvf out): the scripted {caps, fvf}
    {
        const Word args[] = {ptr(a[0]), ptr(a[1])};
        row(key, self, args, 2, nullptr, 0);
        if (e.n) {
            if (e.n != 2) fail();
            if (a[0]) *at(a[0]) = e.out[0];
            if (a[1]) *at(a[1]) = e.out[1];
        }
        return e.reply;
    }
    case activeWindow:
        row(key, 0, nullptr, 0, nullptr, 0);
        return e.reply;
    case clientRect: // GetClientRect(window, rect)
    {
        const Word args[] = {a[0], ptr(a[1])};
        row(key, 0, args, 2, at(a[1]), 4);
        if (e.n) {
            if (e.n != 4) fail();
            copy(a[1], e.out, 4);
        }
        return e.reply;
    }
    case formatText: // wsprintfA(buffer, format, argument): "%ld" only
    {
        const Word args[] = {ptr(a[0]), ptr(a[1]), a[2]};
        const Word n = text(a[1], payload, 64);
        row(key, 0, args, 3, payload, n);
        const char* f = reinterpret_cast<const char*>(a[1]);
        char* out = reinterpret_cast<char*>(a[0]);
        Word length = 0;
        for (Word i = 0; f[i]; ++i) {
            if (f[i] == '%' && f[i + 1] == 'l' && f[i + 2] == 'd') {
                char digits[12];
                Word d = 0;
                const bool negative = (a[2] >> 31) != 0;
                Word magnitude = negative ? 0 - a[2] : a[2];
                do {
                    digits[d++] = char('0' + magnitude % 10);
                    magnitude /= 10;
                } while (magnitude);
                if (negative) out[length++] = '-';
                while (d) out[length++] = digits[--d];
                i += 2;
            } else {
                out[length++] = f[i];
            }
        }
        out[length] = 0;
        return length;
    }
    case createFile: // CreateFileA(name, access, share, security, disposition, attributes, template)
    {
        const Word args[] = {ptr(a[0]), a[1], a[2], a[3], a[4], a[5], a[6]};
        const Word n = text(a[0], payload, 64);
        row(key, 0, args, 7, payload, n);
        return e.reply;
    }
    case writeFile: // WriteFile(file, buffer, count, written, overlapped)
    {
        const Word args[] = {a[0], ptr(a[1]), a[2], ptr(a[3]), a[4]};
        if (a[2] > 0x100) fail();
        std::memcpy(payload, at(a[1]), a[2]);
        row(key, 0, args, 5, payload, (a[2] + 3) / 4);
        if (e.n) *at(a[3]) = e.out[0];
        return e.reply;
    }
    case messageBox: // MessageBoxA(window, text, caption, style)
    {
        const Word args[] = {a[0], ptr(a[1]), ptr(a[2]), a[3]};
        Word n = text(a[1], payload, 48);
        n += text(a[2], payload + n, 64 - n);
        row(key, 0, args, 4, payload, n);
        return e.reply;
    }
    case fileSize: // GetFileSize(file, high): the pointer as 1/0
    {
        const Word args[] = {a[0], ptr(a[1])};
        row(key, 0, args, 2, nullptr, 0);
        return e.reply;
    }
    case readFile: // ReadFile(file, buffer, count, read, overlapped): {read, buffer words}
    {
        const Word args[] = {a[0], ptr(a[1]), a[2], ptr(a[3]), a[4]};
        payload[0] = *at(a[3]);
        row(key, 0, args, 5, payload, 1);
        if (e.n) {
            if (e.n - 1 > a[2] / 4) fail();
            *at(a[3]) = e.out[0];
            copy(a[1], e.out + 1, e.n - 1);
        }
        return e.reply;
    }
    case createMapping: // CreateFileMappingA(file, security, protect, high, low, name)
    {
        const Word args[] = {a[0], ptr(a[1]), a[2], a[3], a[4], ptr(a[5])};
        row(key, 0, args, 6, nullptr, 0);
        return e.reply;
    }
    case mapView: // MapViewOfFile(mapping, access, high, low, bytes)
        row(key, 0, a, 5, nullptr, 0);
        return e.reply;
    case unmapView: // UnmapViewOfFile(base)
        row(key, 0, a, 1, nullptr, 0);
        return e.reply;
    case timeGetTimeSlot:
    case lastError:
        row(key, 0, nullptr, 0, nullptr, 0);
        return e.reply;
    case fileAttributes: // GetFileAttributesA(name): the name as the payload
    {
        const Word args[] = {ptr(a[0])};
        const Word n = text(a[0], payload, 64);
        row(key, 0, args, 1, payload, n);
        return e.reply;
    }
    case mallocRva:
    case newRva:
        row(key, 0, a, 1, nullptr, 0);
        return block(a[0], e.reply);
    case freeRva:
    case deleteRva:
        row(key, 0, a, 1, nullptr, 0);
        return 0;
    default:
        for (Word s : stubRvas)
            if (key == s) {
                row(key, 0, nullptr, 0, nullptr, 0);
                return 0;
            }
        fail();
    }
}

#define NGI_METHOD0(name, key) \
    Word __stdcall name(Word self) { return com(key, self, nullptr); }
#define NGI_METHOD1(name, key) \
    Word __stdcall name(Word self, Word a0) \
    { \
        const Word a[] = {a0}; \
        return com(key, self, a); \
    }
#define NGI_METHOD2(name, key) \
    Word __stdcall name(Word self, Word a0, Word a1) \
    { \
        const Word a[] = {a0, a1}; \
        return com(key, self, a); \
    }
#define NGI_METHOD3(name, key) \
    Word __stdcall name(Word self, Word a0, Word a1, Word a2) \
    { \
        const Word a[] = {a0, a1, a2}; \
        return com(key, self, a); \
    }
#define NGI_METHOD4(name, key) \
    Word __stdcall name(Word self, Word a0, Word a1, Word a2, Word a3) \
    { \
        const Word a[] = {a0, a1, a2, a3}; \
        return com(key, self, a); \
    }
#define NGI_METHOD5(name, key) \
    Word __stdcall name(Word self, Word a0, Word a1, Word a2, Word a3, Word a4) \
    { \
        const Word a[] = {a0, a1, a2, a3, a4}; \
        return com(key, self, a); \
    }

NGI_METHOD2(drawQuery, draw + 0x00)
NGI_METHOD0(drawRelease, draw + 0x08)
NGI_METHOD3(drawClipper, draw + 0x10)
NGI_METHOD4(drawPalette, draw + 0x14)
NGI_METHOD3(drawSurface, draw + 0x18)
NGI_METHOD4(drawModes, draw + 0x20)
NGI_METHOD2(drawCaps, draw + 0x2c)
NGI_METHOD1(drawMode, draw + 0x30)
NGI_METHOD0(drawRestore, draw + 0x4c)
NGI_METHOD2(drawLevel, draw + 0x50)
NGI_METHOD5(drawSetMode, draw + 0x54)
NGI_METHOD3(drawVidMem, draw + 0x5c)
NGI_METHOD2(drawIdentifier, draw + 0x6c)
NGI_METHOD0(d3dRelease, d3d + 0x08)
NGI_METHOD2(d3dDevices, d3d + 0x0c)
NGI_METHOD3(d3dDevice, d3d + 0x10)
NGI_METHOD3(d3dBuffer, d3d + 0x14)
NGI_METHOD3(d3dZFormats, d3d + 0x18)
NGI_METHOD0(deviceRelease, device + 0x08)
NGI_METHOD2(deviceFormats, device + 0x10)
NGI_METHOD1(deviceDirect3D, device + 0x1c)
NGI_METHOD2(deviceTarget, device + 0x20)
NGI_METHOD2(deviceTransform, device + 0x2c)
NGI_METHOD1(deviceViewport, device + 0x34)
NGI_METHOD2(deviceSetState, device + 0x50)
NGI_METHOD2(deviceGetState, device + 0x54)
NGI_METHOD0(deviceBegin, device + 0x58)
NGI_METHOD1(deviceEnd, device + 0x5c)
NGI_METHOD3(deviceGetStage, device + 0x90)
NGI_METHOD3(deviceSetStage, device + 0x94)
NGI_METHOD5(deviceDrawVb, device + 0x7c)
Word __stdcall deviceDrawIndexedVb(Word self, Word a0, Word a1, Word a2, Word a3, Word a4, Word a5, Word a6)
{
    const Word a[] = {a0, a1, a2, a3, a4, a5, a6};
    return com(device + 0x80, self, a);
}
NGI_METHOD1(deviceValidate, device + 0x98)
NGI_METHOD1(deviceDelete, device + 0xa4)
NGI_METHOD0(surfaceRelease, surface + 0x08)
NGI_METHOD1(surfaceAttach, surface + 0x0c)
NGI_METHOD2(surfaceDetach, surface + 0x20)
NGI_METHOD2(surfaceAttached, surface + 0x30)
NGI_METHOD1(surfaceDesc, surface + 0x58)
NGI_METHOD1(surfaceClipper, surface + 0x70)
NGI_METHOD4(surfaceLock, surface + 0x64)
NGI_METHOD1(surfacePalette, surface + 0x7c)
NGI_METHOD1(surfaceUnlock, surface + 0x80)
NGI_METHOD0(paletteRelease, palette + 0x08)
NGI_METHOD0(clipperRelease, clipper + 0x08)
NGI_METHOD2(clipperWindow, clipper + 0x20)
NGI_METHOD0(bufferRelease, buffer + 0x08)
NGI_METHOD3(bufferLock, buffer + 0x0c)
NGI_METHOD0(bufferUnlock, buffer + 0x10)

Word __fastcall textureRelease(Word self) { return com(texture + 0x04, self, nullptr); }
Word __fastcall rendererQuery(Word self, Word id, Word out)
{
    const Word a[] = {id, out};
    return com(renderer + 0x00, self, a);
}
Word __fastcall rendererDesc(Word self, Word caps, Word fvf)
{
    const Word a[] = {caps, fvf};
    return com(renderer + 0x10, self, a);
}

Word __stdcall drawCreateEx(Word a0, Word a1, Word a2, Word a3)
{
    const Word a[] = {a0, a1, a2, a3};
    return com(createEx, 0, a);
}
Word __stdcall drawEnumerateA(Word a0, Word a1)
{
    const Word a[] = {a0, a1};
    return com(enumerateA, 0, a);
}
Word __stdcall drawEnumerateEx(Word a0, Word a1, Word a2)
{
    const Word a[] = {a0, a1, a2};
    return com(enumerateEx, 0, a);
}

#define NGI_IMPORT0(name, key) \
    Word __stdcall name() { return com(key, 0, nullptr); }
#define NGI_IMPORT1(name, key) \
    Word __stdcall name(Word a0) \
    { \
        const Word a[] = {a0}; \
        return com(key, 0, a); \
    }
#define NGI_IMPORT2(name, key) \
    Word __stdcall name(Word a0, Word a1) \
    { \
        const Word a[] = {a0, a1}; \
        return com(key, 0, a); \
    }

NGI_IMPORT0(importActiveWindow, activeWindow)
NGI_IMPORT1(importRegClose, regClose)
NGI_IMPORT1(importCloseHandle, closeHandle)
NGI_IMPORT1(importExit, exitProcess)
NGI_IMPORT1(importFreeLibrary, freeLibrary)
NGI_IMPORT1(importMetrics, metrics)
NGI_IMPORT1(importGetDc, getDc)
NGI_IMPORT2(importDeviceCaps, deviceCaps)
NGI_IMPORT2(importClientRect, clientRect)
NGI_IMPORT2(importReleaseDc, releaseDc)
NGI_IMPORT2(importBadWrite, badWrite)
NGI_IMPORT0(importTime, timeGetTimeSlot)
NGI_IMPORT0(importLastError, lastError)
NGI_IMPORT1(importUnmapView, unmapView)
NGI_IMPORT1(importFileAttributes, fileAttributes)
NGI_IMPORT2(importFileSize, fileSize)

Word __stdcall importRegOpen(Word a0, Word a1, Word a2, Word a3, Word a4)
{
    const Word a[] = {a0, a1, a2, a3, a4};
    return com(regOpen, 0, a);
}
Word __stdcall importRegQuery(Word a0, Word a1, Word a2, Word a3, Word a4, Word a5)
{
    const Word a[] = {a0, a1, a2, a3, a4, a5};
    return com(regQuery, 0, a);
}
Word __stdcall importWriteFile(Word a0, Word a1, Word a2, Word a3, Word a4)
{
    const Word a[] = {a0, a1, a2, a3, a4};
    return com(writeFile, 0, a);
}
Word __stdcall importCreateFile(Word a0, Word a1, Word a2, Word a3, Word a4, Word a5, Word a6)
{
    const Word a[] = {a0, a1, a2, a3, a4, a5, a6};
    return com(createFile, 0, a);
}
Word __stdcall importReadFile(Word a0, Word a1, Word a2, Word a3, Word a4)
{
    const Word a[] = {a0, a1, a2, a3, a4};
    return com(readFile, 0, a);
}
Word __stdcall importCreateMapping(Word a0, Word a1, Word a2, Word a3, Word a4, Word a5)
{
    const Word a[] = {a0, a1, a2, a3, a4, a5};
    return com(createMapping, 0, a);
}
Word __stdcall importMapView(Word a0, Word a1, Word a2, Word a3, Word a4)
{
    const Word a[] = {a0, a1, a2, a3, a4};
    return com(mapView, 0, a);
}
Word __stdcall importMessageBox(Word a0, Word a1, Word a2, Word a3)
{
    const Word a[] = {a0, a1, a2, a3};
    return com(messageBox, 0, a);
}
Word __cdecl importPrintf(Word a0, Word a1, Word a2)
{
    const Word a[] = {a0, a1, a2};
    return com(formatText, 0, a);
}

Word __cdecl crtMalloc(Word size) { return com(mallocRva, 0, &size); }
void __cdecl crtFree(Word block) { com(freeRva, 0, &block); }
Word __cdecl crtNew(Word size) { return com(newRva, 0, &size); }
void __cdecl crtDelete(Word block) { com(deleteRva, 0, &block); }
void __cdecl stub0() { com(stubRvas[0], 0, nullptr); }
void __cdecl stub1() { com(stubRvas[1], 0, nullptr); }
void __cdecl stub2() { com(stubRvas[2], 0, nullptr); }
void __cdecl stub3() { com(stubRvas[3], 0, nullptr); }
void __cdecl stub4() { com(stubRvas[4], 0, nullptr); }
Word __stdcall rsLoadStub(Word library, Word flags)
{
    const Word a[] = {library, flags};
    return com(rsLoadRva, 0, a);
}
Word __stdcall rsLoadFastStub(Word library, Word index, Word flags)
{
    const Word a[] = {library, index, flags};
    return com(rsLoadFastRva, 0, a);
}
Word __stdcall rsInfoStub(Word library, Word index, Word info)
{
    const Word a[] = {library, index, info};
    return com(rsInfoRva, 0, a);
}
Word __stdcall rsPackStub(Word library, Word index)
{
    const Word a[] = {library, index};
    return com(rsPackRva, 0, a);
}

// Any vtable slot no thunk serves: the stack layout is unknown, so leave.
void __cdecl unexpectedSlot() { fail(); }

const Method* find(Word rva)
{
    for (const auto& m : methods)
        if (m.rva == rva) return &m;
    return nullptr;
}

bool valid(const Method& m, const Packet& p)
{
    if (p.calls || p.logUsed || p.fault || p.exited || p.exitCode || (p.control & 0xffff0000)
        || (p.control & 0xe0c0) != 0x40 || (p.status & 0xffff8080) || (p.tags & 0xffff0000)
        || p.arena != arenaBase || p.dump > 1 || (p.mxcsr & 0xffff0000))
        return false;
    for (Word w : p.pad0)
        if (w) return false;
    for (Word w : p.pad1)
        if (w) return false;
    for (Word w : p.log)
        if (w) return false;
    if ((!m.ecx && p.ecx) || (!m.edx && p.edx)) return false;
    for (Word i = m.count; i < 8; ++i)
        if (p.args[i]) return false;
    return true;
}


#pragma warning(push)
#pragma warning(disable : 4611)
__declspec(noinline) Word callEntry(void* target, Word ecxValue, Word edxValue, const Word* stack, Word count,
    FLOATING_SAVE_AREA* fp, Word* mxcsr, Word* moved)
{
    Word result, delta, saved;
    uint16_t gameControl = 0x007f;
    __asm {
        stmxcsr saved
        mov eax, mxcsr
        ldmxcsr [eax]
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
        mov ecx, ecxValue
        mov edx, edxValue
        mov eax, fp
        frstor [eax]
        xor eax, eax
        call target
        mov edx, esp
        mov esp, esi
        sub edx, esi
        mov delta, edx
        mov result, eax
        mov eax, fp
        fnsave [eax]
        fldcw gameControl
        mov eax, mxcsr
        stmxcsr [eax]
        ldmxcsr saved
    }
    *moved = delta;
    return result;
}

int faultFilter(EXCEPTION_POINTERS* e, Word* eip)
{
    if (e->ExceptionRecord->ExceptionCode != EXCEPTION_ACCESS_VIOLATION) return EXCEPTION_CONTINUE_SEARCH;
    *eip = e->ContextRecord->Eip;
    return EXCEPTION_EXECUTE_HANDLER;
}

// 0 = returned, 1 = ExitProcess, 2 = harness failure, 3 = fault.
int guardedCall(void* target, Packet& p, Word count, FLOATING_SAVE_AREA* fp, Word& eax, Word& moved, Word& eip)
{
    Context& c = *active;
    Word mxcsr = p.mxcsr;
    __try {
        const int jumped = setjmp(c.jump);
        if (jumped) {
            Word restore = 0x1f80;
            uint16_t control = 0x007f;
            __asm ldmxcsr restore
            __asm fldcw control
            return jumped;
        }
        eax = callEntry(target, p.ecx, p.edx, p.args, count, fp, &mxcsr, &moved);
    } __except (faultFilter(GetExceptionInformation(), &eip)) {
        Word restore = 0x1f80;
        uint16_t control = 0x007f;
        __asm ldmxcsr restore
        __asm fldcw control
        return 3;
    }
    p.mxcsr = mxcsr;
    return 0;
}
#pragma warning(pop)

struct Patch {
    Word rva, length;
    BYTE bytes[5], saved[5];
    DWORD protection;
};

Patch jump(Word base, Word rva, const void* hook)
{
    Patch patch = {rva, 5, {0xe9}};
    const Word rel = address(hook) - (base + rva + 5);
    std::memcpy(patch.bytes + 1, &rel, sizeof(rel));
    return patch;
}

Status invokePacket(void* entry, BYTE* memory, Packet& p, Word& value);

Status invoke(void* entry, BYTE* memory, BYTE* bytes, Word& value)
{
    auto* packet = static_cast<Packet*>(VirtualAlloc(nullptr, sizeof(Packet), MEM_RESERVE | MEM_COMMIT,
        PAGE_READWRITE));
    if (!packet) return Status::invalidMemory;
    std::memcpy(packet, bytes, sizeof(Packet));
    const Status status = invokePacket(entry, memory, *packet, value);
    if (status == Status::success) std::memcpy(bytes, packet, sizeof(Packet));
    VirtualFree(packet, 0, MEM_RELEASE);
    return status;
}

Status invokePacket(void* entry, BYTE* memory, Packet& p, Word& value)
{

    const Word base = address(memory) - anchorRva;
    const Word rva = address(entry) - base;
    const Method* m = find(rva);
    if (base != imageVa) return Status::invalidMemory;
    if (!m || rva != p.rva) return Status::invalidEntry;
    if (!valid(*m, p)) return Status::invalidPacket;

    auto words = [&](Word at) { return reinterpret_cast<Word*>(base + at); };
    if (p.dump) {
        for (const auto& r : ranges) std::memcpy(reinterpret_cast<Word*>(&p) + r.at, words(r.rva), r.words * 4);
        value = p.eax = 0;
        return Status::success;
    }

    void* arena = VirtualAlloc(reinterpret_cast<void*>(arenaBase), arenaBytes, MEM_RESERVE | MEM_COMMIT,
        PAGE_READWRITE);
    if (address(arena) != arenaBase) {
        if (arena) VirtualFree(arena, 0, MEM_RELEASE);
        return Status::invalidMemory;
    }
    void* objects = VirtualAlloc(reinterpret_cast<void*>(objectBase), objectBytes, MEM_RESERVE | MEM_COMMIT,
        PAGE_READWRITE);
    if (address(objects) != objectBase) {
        if (objects) VirtualFree(objects, 0, MEM_RELEASE);
        VirtualFree(arena, 0, MEM_RELEASE);
        return Status::invalidMemory;
    }
    std::memcpy(arena, p.memory, arenaBytes);

    static void* vtables[kindCount][vtableSlots];
    for (auto& table : vtables)
        for (auto& slot : table) slot = reinterpret_cast<void*>(&unexpectedSlot);
    auto method = [&](Word key, auto* thunk) { vtables[key >> 12][(key & 0xfff) / 4] = reinterpret_cast<void*>(thunk); };
    method(draw + 0x00, &drawQuery);
    method(draw + 0x08, &drawRelease);
    method(draw + 0x10, &drawClipper);
    method(draw + 0x14, &drawPalette);
    method(draw + 0x18, &drawSurface);
    method(draw + 0x20, &drawModes);
    method(draw + 0x2c, &drawCaps);
    method(draw + 0x30, &drawMode);
    method(draw + 0x4c, &drawRestore);
    method(draw + 0x50, &drawLevel);
    method(draw + 0x54, &drawSetMode);
    method(draw + 0x5c, &drawVidMem);
    method(draw + 0x6c, &drawIdentifier);
    method(d3d + 0x08, &d3dRelease);
    method(d3d + 0x0c, &d3dDevices);
    method(d3d + 0x10, &d3dDevice);
    method(d3d + 0x14, &d3dBuffer);
    method(d3d + 0x18, &d3dZFormats);
    method(device + 0x08, &deviceRelease);
    method(device + 0x10, &deviceFormats);
    method(device + 0x1c, &deviceDirect3D);
    method(device + 0x20, &deviceTarget);
    method(device + 0x2c, &deviceTransform);
    method(device + 0x34, &deviceViewport);
    method(device + 0x50, &deviceSetState);
    method(device + 0x54, &deviceGetState);
    method(device + 0x58, &deviceBegin);
    method(device + 0x5c, &deviceEnd);
    method(device + 0x90, &deviceGetStage);
    method(device + 0x94, &deviceSetStage);
    method(device + 0x7c, &deviceDrawVb);
    method(device + 0x80, &deviceDrawIndexedVb);
    method(device + 0x98, &deviceValidate);
    method(device + 0xa4, &deviceDelete);
    method(surface + 0x08, &surfaceRelease);
    method(surface + 0x0c, &surfaceAttach);
    method(surface + 0x20, &surfaceDetach);
    method(surface + 0x30, &surfaceAttached);
    method(surface + 0x58, &surfaceDesc);
    method(surface + 0x70, &surfaceClipper);
    method(surface + 0x64, &surfaceLock);
    method(surface + 0x7c, &surfacePalette);
    method(surface + 0x80, &surfaceUnlock);
    method(palette + 0x08, &paletteRelease);
    method(clipper + 0x08, &clipperRelease);
    method(clipper + 0x20, &clipperWindow);
    method(texture + 0x04, &textureRelease);
    method(buffer + 0x08, &bufferRelease);
    method(buffer + 0x0c, &bufferLock);
    method(buffer + 0x10, &bufferUnlock);
    method(renderer + 0x00, &rendererQuery);
    method(renderer + 0x10, &rendererDesc);
    for (Word k = 1; k < kindCount; ++k)
        for (Word i = 0; i < objectSlots; ++i) *at(objectBase + k * 0x100 + i * 0x10) = address(vtables[k]);

    Context c = {};
    c.p = &p;
    c.base = base;
    for (Word k = 0; k < kindCount; ++k) c.created[k] = firstCreated;

    FLOATING_SAVE_AREA fp = {};
    fp.ControlWord = p.control;
    fp.StatusWord = p.status;
    fp.TagWord = p.tags;
    std::memcpy(fp.RegisterArea, p.st, sizeof(p.st));

    // .data: save the image words, load the packet's.
    Word saved[savedWords];
    {
        Word* s = saved;
        for (const auto& r : ranges) {
            std::memcpy(s, words(r.rva), r.words * 4);
            s += r.words;
        }
    }
    const Word savedErrno[] = {*words(errnoRva), *words(doserrnoRva)};
    const Word procRvas[] = {createEx, enumerateA, enumerateEx};
    const Word procHooks[] = {address(&drawCreateEx), address(&drawEnumerateA), address(&drawEnumerateEx)};
    Word procTokens[3] = {};

    // Code patches: the CRT heap and the rs* entries always, the error-exit
    // callees for 0x2a10.
    Patch patches[16];
    Word patchCount = 0;
    patches[patchCount++] = jump(base, mallocRva, &crtMalloc);
    patches[patchCount++] = jump(base, freeRva, &crtFree);
    patches[patchCount++] = jump(base, newRva, &crtNew);
    patches[patchCount++] = jump(base, deleteRva, &crtDelete);
    patches[patchCount++] = jump(base, rsLoadRva, &rsLoadStub);
    patches[patchCount++] = jump(base, rsLoadFastRva, &rsLoadFastStub);
    patches[patchCount++] = jump(base, rsInfoRva, &rsInfoStub);
    patches[patchCount++] = jump(base, rsPackRva, &rsPackStub);
    if (rva == 0x2a10) {
        const void* stubs[] = {&stub0, &stub1, &stub2, &stub3, &stub4};
        for (Word i = 0; i < 5; ++i) patches[patchCount++] = jump(base, stubRvas[i], stubs[i]);
    }

    struct Slot {
        Word rva;
        const void* hook;
    };
    const Slot slots[] = {{regOpen, &importRegOpen}, {regQuery, &importRegQuery}, {regClose, &importRegClose},
        {deviceCaps, &importDeviceCaps}, {closeHandle, &importCloseHandle}, {writeFile, &importWriteFile},
        {createFile, &importCreateFile}, {exitProcess, &importExit}, {freeLibrary, &importFreeLibrary},
        {messageBox, &importMessageBox}, {clientRect, &importClientRect}, {activeWindow, &importActiveWindow},
        {formatText, &importPrintf}, {metrics, &importMetrics}, {getDc, &importGetDc},
        {releaseDc, &importReleaseDc}, {badWrite, &importBadWrite}, {unmapView, &importUnmapView},
        {mapView, &importMapView}, {createMapping, &importCreateMapping}, {readFile, &importReadFile},
        {fileSize, &importFileSize}, {lastError, &importLastError}, {fileAttributes, &importFileAttributes},
        {timeGetTimeSlot, &importTime}};
    constexpr Word slotCount = _countof(slots);
    Word oldSlots[slotCount] = {};
    const Word slotBytes = timeGetTimeSlot + 4 - regOpen;
    DWORD slotProtection, discarded;
    if (!VirtualProtect(words(regOpen), slotBytes, PAGE_READWRITE, &slotProtection)) {
        VirtualFree(objects, 0, MEM_RELEASE);
        VirtualFree(arena, 0, MEM_RELEASE);
        return Status::importProtectionChangeFailed;
    }
    Word patched = 0;
    bool protectionFailed = false;
    for (; patched < patchCount; ++patched) {
        auto& patch = patches[patched];
        if (!VirtualProtect(reinterpret_cast<void*>(base + patch.rva), patch.length, PAGE_EXECUTE_READWRITE,
                &patch.protection)) {
            protectionFailed = true;
            break;
        }
        std::memcpy(patch.saved, reinterpret_cast<void*>(base + patch.rva), patch.length);
        std::memcpy(reinterpret_cast<void*>(base + patch.rva), patch.bytes, patch.length);
    }
    FlushInstructionCache(GetCurrentProcess(), nullptr, 0);

    Status status = protectionFailed ? Status::importProtectionChangeFailed : Status::success;
    Word eax = 0, moved = 0, eip = 0;
    int outcome = 0;
    BOOL restored = TRUE;
    auto* savedActive = active;
    __try {
        if (status == Status::success) {
            active = &c;
            for (Word i = 0; i < slotCount; ++i) {
                oldSlots[i] = *words(slots[i].rva);
                *words(slots[i].rva) = address(slots[i].hook);
            }
            for (const auto& r : ranges) std::memcpy(words(r.rva), reinterpret_cast<Word*>(&p) + r.at, r.words * 4);
            for (Word i = 0; i < 3; ++i) {
                procTokens[i] = *words(procRvas[i]);
                if (procTokens[i]) *words(procRvas[i]) = procHooks[i];
            }

            outcome = guardedCall(entry, p, m->count, &fp, eax, moved, eip);

            for (Word i = 0; i < 3; ++i)
                if (procTokens[i] && *words(procRvas[i]) == procHooks[i]) *words(procRvas[i]) = procTokens[i];
            for (const auto& r : ranges) std::memcpy(reinterpret_cast<Word*>(&p) + r.at, words(r.rva), r.words * 4);
            std::memcpy(p.memory, arena, arenaBytes);
        }
    } __finally {
        for (Word i = 0; i < slotCount; ++i)
            if (*words(slots[i].rva) == address(slots[i].hook)) *words(slots[i].rva) = oldSlots[i];
        restored = VirtualProtect(words(regOpen), slotBytes, slotProtection, &discarded);
        while (patched) {
            auto& patch = patches[--patched];
            std::memcpy(reinterpret_cast<void*>(base + patch.rva), patch.saved, patch.length);
            DWORD old;
            restored &= VirtualProtect(reinterpret_cast<void*>(base + patch.rva), patch.length, patch.protection,
                &old);
        }
        FlushInstructionCache(GetCurrentProcess(), nullptr, 0);
        {
            const Word* s = saved;
            for (const auto& r : ranges) {
                std::memcpy(words(r.rva), s, r.words * 4);
                s += r.words;
            }
        }
        *words(errnoRva) = savedErrno[0];
        *words(doserrnoRva) = savedErrno[1];
        VirtualFree(objects, 0, MEM_RELEASE);
        VirtualFree(arena, 0, MEM_RELEASE);
        active = savedActive;
    }
    if (status != Status::success) return status;
    if (!restored) return Status::importProtectionRestoreFailed;
    if (c.bad || outcome == 2) return Status::invalidPacket;
    if (outcome == 3) {
        if (eip - base >= imageBytes) return Status::invalidEntry;
        p.fault = eip - base;
    } else if (outcome == 0) {
        if (moved) return Status::invalidEntry;
        p.eax = eax;
        p.control = fp.ControlWord & 0xffff;
        p.status = fp.StatusWord & 0xffff;
        p.tags = fp.TagWord & 0xffff;
        std::memcpy(p.st, fp.RegisterArea, sizeof(p.st));
    }
    value = p.eax;
    return Status::success;
}

} // namespace ngiConstruct
