// AniMesh.dll 0x17ee0 and 0x26a0, independent x86 binary oracle.
// Build in an x86 Native Tools prompt from the repository root.
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\animesh_scene_solver.cpp /Fo:target\tmp\animesh-scene-solver.obj /Fe:target\tmp\animesh-scene-solver.exe
// target\tmp\animesh-scene-solver.exe "%FPARKAN_GOG_ROOT%\AniMesh.dll" --stdio

#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Half = std::uint16_t;
using Byte = std::uint8_t;
using Matrix = std::array<Word, 16>;
using Row = std::array<Word, 4>;

struct Request {
    Word operation;
    Half status, tags;
    std::array<Byte, 80> st;
    Word mxcsr;
    Matrix matrix;
    Row pivots;
    Word sign;
    Row rhs;
};

struct Response {
    Half control, status, tags, reserved;
    Word mxcsr;
    std::array<Byte, 80> st;
    Matrix matrix;
    Row pivots;
    Word sign;
    Row rhs;
};

// The 32-bit FNSAVE/FRSTOR environment precedes the eight 80-bit registers.
struct FpuImage {
    Word control, status, tags;
    Word pointers[4];
    std::array<Byte, 80> st;
};

static_assert(sizeof(Request) == 192 && sizeof(Response) == 192);
static_assert(sizeof(FpuImage) == 108);
alignas(16) static Byte host[512], result[512];

// A bounded finite row with a normal maximum guarantees that its first-column
// score is ordered, even when its first entry is zero. Later columns retain
// the selected index if all their comparisons are unordered.
static bool safe_factor(const Matrix& matrix) {
    for (unsigned row = 0; row < 4; ++row) {
        Word largest = 0;
        bool finite = true;
        for (unsigned column = 0; column < 4; ++column) {
            const Word absolute = matrix[row * 4 + column] & 0x7fffffff;
            finite &= absolute < 0x7f000000;
            if (absolute > largest) largest = absolute;
        }
        if (finite && largest >= 0x00800000) return true;
    }
    return false;
}

static bool run(BYTE* image, const Request& request, Response& response) {
    const unsigned top = (request.status >> 11) & 7;
    const auto empty = [&](unsigned depth) {
        const unsigned physical = (top + 8 - depth) & 7;
        return ((request.tags >> (physical * 2)) & 3) == 3;
    };
    if (request.operation > 1 || (request.mxcsr & ~0xffffu) != 0 ||
        (request.mxcsr & 0x1f80) != 0x1f80 || (request.status & 0x8080) != 0 ||
        !empty(1) || !empty(2)) return false;
    if (request.operation == 0) {
        if (!safe_factor(request.matrix)) return false;
    } else {
        for (Word pivot : request.pivots) if (pivot >= 4) return false;
    }
    response = {};
    response.matrix = request.matrix;
    response.pivots = request.pivots;
    response.sign = request.sign;
    response.rhs = request.rhs;
    FpuImage before{}, after{};
    before.control = 0x007f;
    before.status = request.status;
    before.tags = request.tags;
    before.st = request.st;
    Word csr = request.mxcsr;
    auto* matrix = response.matrix.data();
    auto* pivots = response.pivots.data();
    auto* argument = request.operation == 0 ? &response.sign : response.rhs.data();
    auto* entry = image + (request.operation == 0 ? 0x17ee0 : 0x26a0);
    __asm {
        fxsave host
        ldmxcsr csr
        frstor before
        mov ecx, matrix
        mov edx, pivots
        push argument
        call entry
        fxsave result
        fnsave after
        fxrstor host
    }
    response.control = static_cast<Half>(after.control);
    response.status = static_cast<Half>(after.status);
    response.tags = static_cast<Half>(after.tags);
    response.st = after.st;
    std::memcpy(&response.mxcsr, result + 24, sizeof(response.mxcsr));
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    auto* image = reinterpret_cast<BYTE*>(load_gog_animesh_image(argv[1]));
    if (!image) return 2;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 ||
        _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    Request request{};
    while (true) {
        const auto read = std::fread(&request, 1, sizeof(request), stdin);
        if (read == 0 && std::feof(stdin)) break;
        if (read != sizeof(request)) return 4;
        Response response{};
        if (!run(image, request, response)) return 5;
        if (std::fwrite(&response, 1, sizeof(response), stdout) != sizeof(response)) return 6;
    }
    if (std::fflush(stdout) != 0) return 7;
    FreeLibrary(reinterpret_cast<HMODULE>(image));
    return 0;
}
