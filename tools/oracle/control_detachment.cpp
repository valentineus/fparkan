// Build x86 with MSVC /std:c++17 /Od /EHsc. Pass the GOG AniMesh.dll path.
// Input and output are fixed-size packets described in control/detachment/tests.rs.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);

struct Image {
    Word control, status, tags, pointers[4];
    BYTE st[80];
};
struct Request {
    Word kind, column, destination;
    std::uint16_t status, tags;
    BYTE st[80];
    std::array<Word, 32> memory;
};
struct Response {
    Word destination;
    std::uint16_t status, tags;
    BYTE st[80];
    std::array<Word, 32> memory;
};
static_assert(sizeof(Image) == 108);
static_assert(sizeof(Request) == 224);
static_assert(sizeof(Response) == 216);

static bool invoke(const BYTE* entry, const Request& request, Response& result, bool pairwise) {
    auto memory = request.memory;
    Word* const destination = memory.data() + request.destination;
    const Word* const matrix = memory.data() + 8;
    const Word column = request.column;
    alignas(16) Image initial{}, final_image{};
    initial.control = 0x007f;
    initial.status = request.status;
    initial.tags = request.tags;
    std::memcpy(initial.st, request.st, sizeof(initial.st));
    alignas(16) BYTE saved[512];
    Word returned;
    if (pairwise) {
        __asm {
            fxsave saved
            frstor initial
            push column
            push matrix
            push destination
            mov eax, entry
            call eax
            add esp, 0ch
            mov returned, eax
            fnsave final_image
            fxrstor saved
        }
    } else {
        __asm {
            fxsave saved
            frstor initial
            mov ecx, destination
            mov edx, matrix
            push column
            mov eax, entry
            call eax
            mov returned, eax
            fnsave final_image
            fxrstor saved
        }
    }
    if (returned != reinterpret_cast<Word>(destination) || (final_image.control & 0xffffu) != 0x007f)
        return false;
    result.destination = request.destination;
    result.status = static_cast<std::uint16_t>(final_image.status);
    result.tags = static_cast<std::uint16_t>(final_image.tags);
    std::memcpy(result.st, final_image.st, sizeof(result.st));
    result.memory = memory;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const HMODULE ani = load_gog_animesh_image(argv[1]);
    const auto control = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Control.dll"));
    const auto terrain = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Terrain.dll"));
    const auto effect = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Effect.dll"));
    if (!ani || !control || !terrain || !effect) return 3;
    const std::array<const BYTE*, 4> entries{
        control + 0xd500, reinterpret_cast<const BYTE*>(ani) + 0xb600,
        terrain + 0x19650, effect + 0x31b0
    };
    for (const auto entry : entries) if (std::memcmp(entries[0], entry, 28) != 0) return 4;
    for (;;) {
        Request request;
        const size_t read = std::fread(&request, 1, sizeof(request), stdin);
        if (!read && std::feof(stdin)) break;
        if (read != sizeof(request) || request.kind > 1 || request.column > 3 ||
            request.destination > 29) return 5;
        Response result{}, other{};
        if (!invoke(request.kind ? terrain + 0x578d0 : entries[0], request, result, request.kind != 0))
            return 6;
        if (!request.kind) {
            for (size_t i = 1; i < entries.size(); ++i) {
                if (!invoke(entries[i], request, other, false) ||
                    std::memcmp(&result, &other, sizeof(result)) != 0) return 7;
            }
        }
        if (std::fwrite(&result, 1, sizeof(result), stdout) != sizeof(result)) return 8;
    }
    return 0;
}
