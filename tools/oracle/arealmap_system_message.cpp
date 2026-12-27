// ArealMap.dll 0x1fe00 and 0x2b0b0, message 4 / argument 0.
// Build in an x86 MSVC tools prompt with /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <intrin.h>
#include <io.h>

using Word = std::uint32_t;
using Message = Word (__fastcall*)(Word*, Word, Word);
static_assert(sizeof(void*) == 4);
static Word image, mode, event_count;
static std::array<Word, 0x2ac / 4> system_words;
static std::array<Word, 1> scene, table;
static Word outer, world, queue;
static std::array<std::array<Word, 10>, 4> events;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok) { if (!ok) std::abort(); }
static Word normalize(Word value) {
    if (value >= ptr(system_words.data()) && value - ptr(system_words.data()) < sizeof(system_words))
        return 0x4000 + value - ptr(system_words.data());
    if (value == ptr(scene.data())) return 0x5000;
    if (value == ptr(table.data())) return 0x6000;
    if (value == ptr(&outer)) return 0x7000;
    if (value == ptr(&world)) return 0x8000;
    if (value == ptr(&queue)) return 0x9000;
    if (value >= image && value < image + 0x50000) return 0x10000000 + value - image;
    return value;
}
static void event(Word kind, Word site, Word a = 0, Word b = 0, Word c = 0, Word d = 0) {
    check(event_count < events.size());
    auto& e = events[event_count++];
    e = {kind, site, a, b, c, d, normalize(system_words[3]), normalize(system_words[4]),
        normalize(system_words[5]), normalize(system_words[6])};
}
static __declspec(noinline) Word __fastcall query(Word* self, Word id, Word* out) {
    const Word site = ptr(_ReturnAddress()) - image - 2;
    event(1, site, normalize(ptr(self)), normalize(self[0]), id, normalize(ptr(out)));
    check(self == scene.data() && id == 0x18 && out == &system_words[4]);
    if (mode >= 2) *out = mode == 3 ? 0 : ptr(&outer);
    return mode <= 2 ? 0 : 0x80000000;
}
static __declspec(noinline) Word __cdecl get_world() {
    event(2, ptr(_ReturnAddress()) - image - 5);
    return mode == 4 ? 0 : ptr(&world);
}
static __declspec(noinline) Word __cdecl get_queue() {
    event(3, ptr(_ReturnAddress()) - image - 5);
    return mode == 5 ? 0 : ptr(&queue);
}
static __declspec(noinline) Word __cdecl process_error(Word message) {
    event(4, ptr(_ReturnAddress()) - image - 5, normalize(message));
    return 0x76543210;
}
static Word replace_import(Word rva, Word value) {
    auto* slot = reinterpret_cast<Word*>(image + rva);
    const Word old = *slot;
    DWORD protection, ignored;
    check(VirtualProtect(slot, sizeof(*slot), PAGE_READWRITE, &protection) != 0);
    *slot = value;
    check(VirtualProtect(slot, sizeof(*slot), protection, &ignored) != 0);
    return old;
}
static void word(Word value) { check(std::fwrite(&value, sizeof(value), 1, stdout) == 1); }
static void run() {
    const Word old_error = replace_import(0x390f0, ptr(reinterpret_cast<const void*>(process_error)));
    const Word old_world = replace_import(0x390f8, ptr(reinterpret_cast<const void*>(get_world)));
    const Word old_queue = replace_import(0x39100, ptr(reinterpret_cast<const void*>(get_queue)));
    table[0] = ptr(reinterpret_cast<const void*>(query));
    scene[0] = ptr(table.data());
    for (mode = 0; mode <= 6; ++mode) {
        for (Word secondary = 0; secondary <= 1; ++secondary) {
            system_words.fill(0xcccccccc);
            system_words[3] = mode == 0 ? 0 : ptr(scene.data());
            system_words[4] = 0xaaaa0010;
            system_words[5] = 0xaaaa0014;
            system_words[6] = 0xaaaa0018;
            event_count = 0;
            const auto call = reinterpret_cast<Message>(image + (secondary ? 0x2b0b0 : 0x1fe00));
            const Word result = call(system_words.data() + secondary, 4, 0);
            word(mode); word(secondary); word(normalize(result));
            for (Word value : system_words) word(normalize(value));
            word(event_count);
            for (Word i = 0; i < event_count; ++i) for (Word value : events[i]) word(value);
        }
    }
    replace_import(0x39100, old_queue);
    replace_import(0x390f8, old_world);
    replace_import(0x390f0, old_error);
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea
    };
    std::vector<wchar_t> path;
    const HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    if (!file) return 3;
    const HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!module) return 4;
    image = ptr(module);
    check(_setmode(_fileno(stdout), _O_BINARY) != -1);
    run();
    check(std::fflush(stdout) == 0);
    return FreeLibrary(module) ? 0 : 5;
}
