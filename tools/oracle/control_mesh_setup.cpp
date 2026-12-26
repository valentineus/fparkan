// Control.dll RVA 0x9950. The fixture supplies live provider callbacks,
// replaceable binding tables and real 0x219b0 devices.
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools/oracle/control_mesh_setup.cpp /Fo:target/oracle/control_mesh_init.obj /Fe:target/oracle/control_mesh_init.exe
#include "gog_image.h"
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Byte = unsigned char;
constexpr Word slots = 3, devices = 2, events = 12;
struct WireBinding { Word node, flags, authoredFlags, initial, rate, a, b; };
struct Track { Word binding, current, previous, target, wrap; };
struct Event { Word kind, node, a, b, c, d; };
struct Packet {
    Word scenario, active, count, deviceCount, eventCount, status, tags, st[20];
    WireBinding bindings[2][slots];
    Word trackCount[devices];
    Track tracks[devices][slots];
    Event trace[events];
    Word eax;
};
static_assert(sizeof(void*) == 4 && sizeof(Packet) == 174 * 4);

struct Authored { Word words[9]; };
struct Binding { Authored* authored; Word node, unused[2], flags; };
static_assert(sizeof(Binding) == 0x14);
struct Context;
struct Provider { Word* methods; Context* context; };
struct Context {
    Packet* packet;
    Word owner[0x5c4 / 4]{};
    Authored authored[2][slots]{};
    Binding bindings[2][slots]{};
    Word methods[13]{};
    Provider provider{methods, this};
    Word device[devices][0x30 / 4]{};
    Track tracks[devices][slots]{};
    Word devicePtrs[devices]{};
    bool flagged = false;
    void record(Event event) {
        if (packet->eventCount < events) packet->trace[packet->eventCount++] = event;
    }
    void activate(Word bank) {
        owner[0x5a4 / 4] = reinterpret_cast<Word>(bindings[bank]);
    }
};

static void __stdcall set_flags(Provider* self, Word node, Word mode, Word mask) {
    auto& ctx = *self->context;
    auto& p = *ctx.packet;
    ctx.record({1, node, mode, mask, 0, 0});
    if (!ctx.flagged) {
        ctx.flagged = true;
        if (p.scenario & 1) ctx.activate(1);
        if (p.scenario & 2) {
            ctx.authored[0][0].words[1] ^= 0x00800001;
            ctx.authored[0][0].words[8] ^= 3;
        }
        if (p.scenario & 4) ctx.owner[0x5a8 / 4] = (ctx.owner[0x5a8 / 4] + 1) % 4;
        if (p.scenario & 0x10) ctx.owner[0x5c0 / 4] = (ctx.owner[0x5c0 / 4] + 1) % 3;
    }
}
static void __stdcall set_endpoints(Provider* self, Word node, const Word* a, const Word* b) {
    auto& ctx = *self->context;
    ctx.record({2, node, a[0], a[1], b[0], b[1]});
    if (ctx.packet->scenario & 8) {
        ctx.authored[0][0].words[3] ^= 0x80000000;
        ctx.authored[0][0].words[8] ^= 3;
    }
}
static void __fastcall set_sample(Provider* self, Word node, Word phase, Word weight) {
    self->context->record({3, node, phase, weight, 0, 0});
}
static Word __stdcall get_flags(Provider* self, Word node) {
    const Word flags = 0x20 | ((node & 1) ? 0x1000 : 0);
    self->context->record({4, node, flags, 0, 0, 0});
    return flags;
}

struct FpuImage { Byte bytes[108]; };
static void restore_fpu(const FpuImage& image) {
    const Byte* p = image.bytes;
    __asm { mov eax, p }
    __asm { frstor [eax] }
}
static void save_fpu(FpuImage& image) {
    Byte* p = image.bytes;
    __asm { mov eax, p }
    __asm { fnsave [eax] }
}

static bool run(Packet& p, Byte* base) {
    if (p.active > 1 || p.count > slots || p.deviceCount > devices || p.eventCount ||
        (p.status & ~0x7f3fU) || (p.tags != 0xffff && p.tags != 0x3fff) ||
        (p.status & 0x3800) != (p.tags == 0x3fff ? 0x3800U : 0U)) return false;
    Context ctx{};
    ctx.packet = &p;
    ctx.provider = {ctx.methods, &ctx};
    ctx.methods[0x1c / 4] = reinterpret_cast<Word>(&get_flags);
    ctx.methods[0x20 / 4] = reinterpret_cast<Word>(&set_flags);
    ctx.methods[0x28 / 4] = reinterpret_cast<Word>(&set_sample);
    ctx.methods[0x30 / 4] = reinterpret_cast<Word>(&set_endpoints);
    ctx.owner[0x20 / 4] = reinterpret_cast<Word>(&ctx.provider);
    ctx.owner[0x5a8 / 4] = p.count;
    ctx.owner[0x5c0 / 4] = p.deviceCount;
    ctx.owner[0x5bc / 4] = reinterpret_cast<Word>(ctx.devicePtrs);
    for (Word bank = 0; bank < 2; ++bank) {
        for (Word i = 0; i < slots; ++i) {
            const auto& w = p.bindings[bank][i];
            auto& a = ctx.authored[bank][i];
            a.words[1] = w.a; a.words[2] = w.b; a.words[3] = w.initial;
            a.words[6] = w.rate; a.words[8] = w.authoredFlags;
            ctx.bindings[bank][i] = {&a, w.node, {}, w.flags};
        }
    }
    ctx.activate(p.active);
    for (Word d = 0; d < devices; ++d) {
        if (p.trackCount[d] > slots) return false;
        for (Word i = 0; i < slots; ++i) {
            if (p.tracks[d][i].binding >= slots) return false;
            ctx.tracks[d][i] = p.tracks[d][i];
        }
        ctx.device[d][0x1c / 4] = reinterpret_cast<Word>(ctx.tracks[d]);
        ctx.device[d][0x20 / 4] = p.trackCount[d];
        ctx.device[d][0x28 / 4] = reinterpret_cast<Word>(&ctx.owner[0x5a0 / 4]);
        ctx.devicePtrs[d] = reinterpret_cast<Word>(ctx.device[d]);
    }
    constexpr Word control = 0x007f;
    FpuImage initial{}, after{};
    std::memcpy(initial.bytes, &control, 2);
    std::memcpy(initial.bytes + 4, &p.status, 2);
    std::memcpy(initial.bytes + 8, &p.tags, 2);
    std::memcpy(initial.bytes + 28, p.st, 80);
    restore_fpu(initial);
    using Setup = Word (__thiscall*)(void*);
    p.eax = reinterpret_cast<Setup>(base + 0x9950)(ctx.owner);
    save_fpu(after);
    Word cw = 0;
    std::memcpy(&cw, after.bytes, 2);
    if (cw != control) return false;
    p.status = p.tags = 0;
    std::memcpy(&p.status, after.bytes + 4, 2);
    std::memcpy(&p.tags, after.bytes + 8, 2);
    std::memcpy(p.st, after.bytes + 28, 80);
    p.active = ctx.owner[0x5a4 / 4] == reinterpret_cast<Word>(ctx.bindings[1]) ? 1 : 0;
    p.count = ctx.owner[0x5a8 / 4];
    p.deviceCount = ctx.owner[0x5c0 / 4];
    for (Word bank = 0; bank < 2; ++bank) {
        for (Word i = 0; i < slots; ++i) {
            auto& w = p.bindings[bank][i];
            const auto& b = ctx.bindings[bank][i];
            const auto& a = ctx.authored[bank][i];
            w = {b.node, b.flags, a.words[8], a.words[3], a.words[6], a.words[1], a.words[2]};
        }
    }
    for (Word d = 0; d < devices; ++d)
        for (Word i = 0; i < slots; ++i) p.tracks[d][i] = ctx.tracks[d][i];
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 1;
    const HMODULE image = map_gog_image(argv[1], 299008, {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,0xdc,
        0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e});
    if (!image) return 2;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    for (;;) {
        Packet p;
        const size_t length = std::fread(&p, 1, sizeof(p), stdin);
        if (!length) return std::ferror(stdin) ? 4 : std::fflush(stdout) ? 5 : 0;
        if (length != sizeof(p)) return 6;
        if (!run(p, reinterpret_cast<Byte*>(image))) return 7;
        if (std::fwrite(&p, 1, sizeof(p), stdout) != sizeof(p)) return 8;
    }
}
