// MSVC x86 /std:c++17 /EHsc /W4 /WX /MT. Run with GOG AniMesh.dll and --stdio.
// Each 432-byte request is an independent cache lifetime. Responses contain
// four 840-byte snapshots. The provider is a typed Scene IID 0x0d boundary.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Key = std::array<BYTE, 64>;
using Manager = std::array<Word, 0xb8 / 4>;
using Lookup = Word (__thiscall*)(Word*, Key*);
using Release = void (__cdecl*)(void*);

struct Request {
    std::array<Key, 6> keys;
    std::array<Word, 4> actions;
    std::array<Word, 8> handles;
};
struct Row { Key key; Word handle; };
struct Event { Word count; std::array<BYTE, 64> text; };
struct Snapshot {
    Word result, count, capacity, nested, events_count;
    std::array<Row, 8> rows;
    std::array<Word, 3> spare;
    std::array<BYTE, 64> scratch, key;
    std::array<Event, 2> events;
};
using Response = std::array<Snapshot, 4>;
static_assert(sizeof(Request) == 432 && sizeof(Snapshot) == 840 && sizeof(Response) == 3360);
struct Probe {
    Lookup lookup;
    Manager* manager;
    Request* request;
    Snapshot* snapshot;
    unsigned step{}, ordinal{};
    bool nested{}, failed{};
};
struct Provider { void** table; Probe* probe; };

static Word __stdcall wear(Provider* provider, const char* text) {
    auto& p = *provider->probe;
    if (p.ordinal >= p.request->handles.size() || p.snapshot->events_count >= 2) {
        p.failed = true;
        return 0;
    }
    const Word handle = p.request->handles[p.ordinal++];
    auto& event = p.snapshot->events[p.snapshot->events_count++];
    event.count = (*p.manager)[0x7c / 4];
    const size_t length = std::strlen(text);
    if (length >= event.text.size()) { p.failed = true; return 0; }
    std::memcpy(event.text.data(), text, length + 1);
    if (!p.nested) {
        const Word action = p.request->actions[p.step];
        if (action & 1) {
            p.nested = true;
            p.snapshot->nested = p.lookup(p.manager->data(), &p.request->keys[4]);
            p.nested = false;
        }
        if (action & 2) p.request->keys[p.step] = p.request->keys[5];
    }
    return handle;
}

static bool run(const BYTE* image, Request& in, Response& out) {
    for (const auto& key : in.keys) {
        if (!std::memchr(key.data(), 0, 32) || !std::memchr(key.data() + 32, 0, 32)) return false;
    }
    for (const Word action : in.actions) if (action > 3) return false;
    const auto lookup = reinterpret_cast<Lookup>(const_cast<BYTE*>(image) + 0x6400);
    const auto release = reinterpret_cast<Release>(const_cast<BYTE*>(image) + 0x14849);
    auto* scratch = const_cast<BYTE*>(image) + 0x23b70;
    std::memset(scratch, 0xa5, 64);
    Manager manager{};
    std::array<void*, 8> table{};
    table[7] = reinterpret_cast<void*>(wear);
    Probe probe{lookup, &manager, &in, nullptr};
    Provider provider{table.data(), &probe};
    manager[0x10 / 4] = reinterpret_cast<Word>(&provider);
    out = {};
    bool ok = true;
    for (unsigned step = 0; step < out.size(); ++step) {
        auto& s = out[step];
        probe.step = step;
        probe.snapshot = &s;
        s.result = lookup(manager.data(), &in.keys[step]);
        s.count = manager[0x7c / 4];
        s.capacity = manager[0x80 / 4];
        if (probe.failed || s.count > s.rows.size() || s.capacity > 9) { ok = false; break; }
        const auto* rows = reinterpret_cast<const Row*>(manager[0x78 / 4]);
        for (Word i = 0; i < s.count; ++i) s.rows[i] = rows[i];
        if (s.capacity > s.count) {
            s.spare = {rows[s.count].key[0], rows[s.count].key[32], rows[s.count].handle};
        }
        std::memcpy(s.scratch.data(), scratch, s.scratch.size());
        s.key = in.keys[step];
    }
    if (manager[0x78 / 4]) release(reinterpret_cast<void*>(manager[0x78 / 4]));
    return ok;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    if (!load_gog_animesh_image(argv[1])) return 2;
    const auto* image = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Effect.dll"));
    if (!image || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 3;
    Request input{};
    Response output{};
    for (;;) {
        const size_t n = std::fread(&input, 1, sizeof(input), stdin);
        if (n == 0 && std::feof(stdin)) break;
        if (n != sizeof(input) || !run(image, input, output)) return 4;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    return std::fflush(stdout) == 0 ? 0 : 6;
}
