// x86 AniMesh.dll +0x3ed0. Redirect allocation and deletion to recorded
// fixed backings so untouched bytes and failure paths remain observable.
#include "gog_image.h"
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr unsigned bytes = 16 * 0x4c;
struct Request { Word requested, length, capacity, has_old, allow, seed; };
struct Reply { Word header[6]; BYTE old[bytes], fresh[bytes]; };
struct Rows { Word untouched; BYTE* data; Word length, capacity; };
static_assert(sizeof(Request) == 24 && sizeof(Reply) == 2456 && sizeof(Rows) == 16);

static Request input;
static Reply output;
static BYTE old_data[bytes], new_data[bytes];
static Rows* active;
static Word calls, size_seen, frees;
static bool valid;

static void fill(BYTE* dst, Word seed) {
    for (Word i = 0; i < bytes; ++i) dst[i] = static_cast<BYTE>((seed + i * 73) ^ (i >> 3));
}

static void* __cdecl allocate(Word size) {
    ++calls;
    size_seen = size;
    return input.allow && size <= bytes ? new_data : nullptr;
}

static void __cdecl release(void* data) {
    ++frees;
    valid &= data == old_data && active->data == old_data &&
             active->length == input.length && active->capacity == input.capacity;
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
    fill(old_data, input.seed);
    fill(new_data, ~input.seed);
    Rows rows{0xdeadbeef, input.has_old ? old_data : nullptr, input.length, input.capacity};
    active = &rows;
    calls = size_seen = frees = 0;
    valid = true;
    using Resize = void (__thiscall *)(Rows*, std::int32_t);
    reinterpret_cast<Resize>(image + 0x3ed0)(&rows, static_cast<std::int32_t>(input.requested));
    valid &= rows.untouched == 0xdeadbeef;
    Word tag = rows.data == old_data ? 1 : rows.data == new_data ? 2 : 0;
    if (rows.data && !tag) return false;
    output.header[0] = tag;
    output.header[1] = rows.length;
    output.header[2] = rows.capacity;
    output.header[3] = calls;
    output.header[4] = size_seen;
    output.header[5] = frees;
    std::memcpy(output.old, old_data, bytes);
    std::memcpy(output.fresh, new_data, bytes);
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
    if (!patch_call(image + 0x3ef2, image + 0x19466, reinterpret_cast<void*>(&allocate)) ||
        !patch_call(image + 0x3f56, image + 0x1935d, reinterpret_cast<void*>(&release))) return 4;
    for (;;) {
        const auto n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(input) || !run(image) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    FreeLibrary(module);
    return std::fflush(stdout) ? 6 : 0;
}
