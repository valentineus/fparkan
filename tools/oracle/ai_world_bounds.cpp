// Ordinary point helpers and the AI world-bounds arithmetic with the original caller frame.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Points = std::array<Word, 24>;

struct Request {
    Word index;
    Word cw;
    Word sw;
    Word tw;
    std::array<BYTE, 80> registers;
    Points points;
};

struct Reply {
    Word constructor;
    Word point;
    Word tail;
    std::array<Word, 6> fields;
    Word cw;
    Word sw;
    Word tw;
    std::array<BYTE, 80> registers;
    Points points;
};

static_assert(sizeof(void*) == 4 && sizeof(Request) == 192 && sizeof(Reply) == 224);
static_assert(offsetof(FLOATING_SAVE_AREA, RegisterArea) == 28);

// AI+f9d0 reserves 0x64 bytes and pushes ESI. Its tail reads eight points
// from the reserved area at ESP+8 and returns by undoing that prologue.
static __declspec(naked) Word run_tail(const BYTE*, Word*) {
    __asm {
        mov edx, [esp + 4]
        mov ecx, [esp + 8]
        push edi
        push offset tail_return
        sub esp, 64h
        push esi
        lea edi, [esp + 8]
        mov esi, ecx
        mov ecx, 18h
        rep movsd
        jmp edx
    tail_return:
        lea edx, [esp - 100]
        sub eax, edx
        push esi
        mov esi, edx
        mov edi, [esp + 16]
        mov ecx, 18h
        rep movsd
        pop esi
        pop edi
        ret
    }
}

static bool run(BYTE* image, const Request& request, Reply& reply) {
    auto points = request.points;
    using Construct = Word(__fastcall*)(Word*);
    using Point = Word(__thiscall*)(Word*, Word);
    const auto create = reinterpret_cast<Construct>(image + 0x10050);
    const auto point = reinterpret_cast<Point>(image + 0x10070);
    const Word base = reinterpret_cast<Word>(points.data());
    reply.constructor = create(points.data()) - base;
    reply.point = point(points.data(), request.index) - base;
    if (points != request.points) return false;

    auto* x = reinterpret_cast<Word*>(image + 0x5537c);
    auto* y = reinterpret_cast<Word*>(image + 0x55544);
    const std::array<Word*, 6> fields = {x - 1, x, x + 1, y - 1, y, y + 1};
    std::array<Word, 6> initial{};
    for (std::size_t i = 0; i < fields.size(); ++i) {
        initial[i] = *fields[i];
        *fields[i] = 0x266f19dc + static_cast<Word>(i);
    }

    FLOATING_SAVE_AREA fp{}, host{};
    fp.ControlWord = request.cw;
    fp.StatusWord = request.sw;
    fp.TagWord = request.tw;
    std::memcpy(fp.RegisterArea, request.registers.data(), request.registers.size());
    const BYTE* tail = image + 0xfa0d;
    Word* rows = points.data();
    Word result;
    __asm {
        fnsave host
        frstor fp
        push rows
        push tail
        call run_tail
        add esp, 8
        mov result, eax
        fnsave fp
        frstor host
    }
    reply.tail = result;
    reply.points = points;
    for (std::size_t i = 0; i < fields.size(); ++i) {
        reply.fields[i] = *fields[i];
        *fields[i] = initial[i];
    }
    reply.cw = fp.ControlWord & 0xffff;
    reply.sw = fp.StatusWord & 0xffff;
    reply.tw = fp.TagWord & 0xffff;
    std::memcpy(reply.registers.data(), fp.RegisterArea, reply.registers.size());
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> expected = {
        0xc1, 0x9c, 0xd6, 0xcd, 0x31, 0xcd, 0x28, 0x96,
        0xf8, 0xc4, 0xba, 0x0f, 0x0e, 0x70, 0x0d, 0xd3,
        0x40, 0x8a, 0xec, 0x81, 0x82, 0xda, 0xaf, 0x48,
        0x63, 0xd9, 0x8a, 0x7d, 0x23, 0x3a, 0x2a, 0xbc,
    };
    std::vector<wchar_t> path;
    const HANDLE checked = open_gog_image(argv[1], 364544, expected, path);
    if (checked == nullptr) return 3;
    const auto module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    const auto error = GetLastError();
    CloseHandle(checked);
    if (module == nullptr) {
        std::fprintf(stderr, "AI.dll loader error %lu\n", error);
        return 4;
    }
    int code = 0;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) {
        code = 5;
    } else {
        for (;;) {
            Request request{};
            const auto count = std::fread(&request, 1, sizeof(request), stdin);
            if (count == 0 && std::feof(stdin)) break;
            Reply reply{};
            if (count != sizeof(request) || !run(reinterpret_cast<BYTE*>(module), request, reply)
                || std::fwrite(&reply, sizeof(reply), 1, stdout) != 1) {
                code = 6;
                break;
            }
        }
    }
    if (!FreeLibrary(module)) return 7;
    return code;
}
