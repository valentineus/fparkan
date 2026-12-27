// x86 AniMesh.dll +0x16a00. The three direct calls and virtual slot +0x58
// are observed through controlled callbacks. The loader is not emulated here.
#include "gog_image.h"
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
struct Request { Word file, name, owner, argument, allocate, construct, load, release; };
struct Reply { Word offset, count, events[4][4]; };
static_assert(sizeof(Request) == 32 && sizeof(Reply) == 72);

static Request input;
static Reply output;
static Word object[0x7bc / 4], vtable[0x5c / 4];
static bool valid;

static void event(Word kind, Word a, Word b, Word c) {
    if (output.count >= 4) { valid = false; return; }
    Word* record = output.events[output.count++];
    record[0] = kind; record[1] = a; record[2] = b; record[3] = c;
}

static void* __cdecl allocate(Word size) {
    event(1, size, 0, 0);
    return input.allocate ? object : nullptr;
}

static void* __fastcall construct(Word* self, void*, Word owner, Word argument) {
    valid &= self == object;
    event(2, owner, argument, self == object ? 1 : 0);
    if (!input.construct) return nullptr;
    self[0] = reinterpret_cast<Word>(vtable);
    return self;
}

static Word __fastcall load(Word* self, void*, Word file, Word name) {
    valid &= self == object;
    event(3, file, name, self == object ? 1 : 0);
    return input.load ? reinterpret_cast<Word>(self) : 0;
}

static void* __fastcall destroy(Word* self, void*, Word flags) {
    valid &= self == object;
    event(4, flags, self == object ? 1 : 0, 0);
    return self;
}

static bool patch_call(BYTE* at, BYTE* expected, const void* replacement) {
    Word relative;
    std::memcpy(&relative, at + 1, 4);
    if (at[0] != 0xe8 || reinterpret_cast<Word>(at + 5) + relative !=
            reinterpret_cast<Word>(expected)) return false;
    DWORD protection, ignored;
    if (!VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &protection)) return false;
    relative = reinterpret_cast<Word>(replacement) - reinterpret_cast<Word>(at + 5);
    std::memcpy(at + 1, &relative, 4);
    FlushInstructionCache(GetCurrentProcess(), at, 5);
    return VirtualProtect(at, 5, protection, &ignored) != 0;
}

static bool run(BYTE* image) {
    std::memset(&output, 0, sizeof(output));
    std::memset(object, 0, sizeof(object));
    valid = true;
    using Entry = void* (__stdcall *)(Word, Word, Word, Word);
    auto entry = reinterpret_cast<Entry>(image + 0x16a00);
    void* result = entry(input.file, input.name, input.owner, input.argument);
    if (result) {
        if (result != reinterpret_cast<BYTE*>(object) + 0x130) return false;
        output.offset = 0x130;
        if (input.release) {
            using Destroy = void* (__thiscall *)(Word*, Word);
            auto release = reinterpret_cast<Destroy>(vtable[0x58 / 4]);
            release(object, 1);
        }
    }
    return valid;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,
        0x61,0xb9,0x42,0x93,0x14,0x38,0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e};
    HMODULE module = map_gog_image(argv[1], 172032, sha);
    if (!module) return 3;
    BYTE* image = reinterpret_cast<BYTE*>(module);
    reinterpret_cast<void (__cdecl*)()>(image + 0x2cd0)();
    if (!patch_call(image + 0x16a18, image + 0x19466, reinterpret_cast<void*>(&allocate)) ||
        !patch_call(image + 0x16a30, image + 0x1000, reinterpret_cast<void*>(&construct)) ||
        !patch_call(image + 0x16a3f, image + 0x2ff0, reinterpret_cast<void*>(&load))) return 4;
    vtable[0x58 / 4] = reinterpret_cast<Word>(&destroy);
    for (;;) {
        const auto n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(input) || !run(image) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    FreeLibrary(module);
    return std::fflush(stdout) ? 6 : 0;
}
