// x86 AniMesh.dll +0x173d0 and +0x1000. Build with /EHsc /O2 /W4 /WX /MT.
#include "gog_image.h"
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr unsigned scene_bytes = 0x7bc;
struct Fp { Word status, tags; BYTE st[8][10]; };
struct Image { Word control, status, tags, pointers[4]; BYTE st[8][10]; };
struct Request {
    Word mode, allocate, owner, argument;
    Word scene[scene_bytes / 4];
    Fp fp;
};
struct Reply {
    Word returned_this, calls, size, before_allocation[7];
    Word scene[scene_bytes / 4];
    Fp fp;
};
static_assert(sizeof(Image) == 108 && sizeof(Fp) == 88);
static_assert(sizeof(Request) == 2084 && sizeof(Reply) == 2108);

static BYTE* image;
static Word* active_scene;
static Word allocation_enabled, calls, size_seen, before_allocation[7];
static Word children[10];
alignas(16) static BYTE host_fp[512];

static void* __cdecl allocate(Word size) {
    ++calls;
    size_seen = size;
    std::memcpy(before_allocation, active_scene, sizeof(before_allocation));
    return allocation_enabled ? children : nullptr;
}

static Word address(const void* p) { return reinterpret_cast<Word>(p); }
static bool normalize(Word& value, Word actual, Word normalized) {
    if (value != actual) return false;
    value = normalized;
    return true;
}

static bool run(const Request& request, Reply& reply) {
    if (request.mode > 1 || request.allocate > 1) return false;
    std::memset(&reply, 0, sizeof(reply));
    std::memcpy(reply.scene, request.scene, scene_bytes);
    active_scene = reply.scene;
    allocation_enabled = request.allocate;
    calls = size_seen = 0;
    std::memset(before_allocation, 0, sizeof(before_allocation));
    Image initial{}, final{};
    initial.control = 0x007f;
    initial.status = request.fp.status;
    initial.tags = request.fp.tags;
    std::memcpy(initial.st, request.fp.st, sizeof(initial.st));
    void* entry = image + (request.mode ? 0x1000 : 0x173d0);
    Word self = address(active_scene), owner = request.owner, argument = request.argument;
    Word result;
    __asm {
        fxsave host_fp
        frstor initial
        mov ecx, self
        push argument
        push owner
        call dword ptr [entry]
        mov result, eax
        fnsave final
        fxrstor host_fp
    }
    reply.returned_this = result == self;
    reply.calls = calls;
    reply.size = size_seen;
    std::memcpy(reply.before_allocation, before_allocation, sizeof(before_allocation));
    if (!normalize(reply.before_allocation[0], address(image + 0x20d84), 0x10020d84)) return false;
    auto& words = reply.scene;
    if (!normalize(words[0], address(image + (request.mode ? 0x201d4 : 0x20d28)),
                   request.mode ? 0x100201d4 : 0x10020d28)) return false;
    if (!normalize(words[0x10 / 4], request.allocate ? address(children) : 0,
                   request.allocate ? 0x61000000 : 0)) return false;
    if (request.mode) {
        for (const auto& slot : std::array<std::array<Word, 3>, 7>{{
                 {0x130, address(image + 0x201cc), 0x100201cc},
                 {0x134, address(image + 0x201c0), 0x100201c0},
                 {0x198, self, 0x60000000},
                 {0x1b0, self, 0x60000000},
                 {0x1ec, self + 0x130, 0x60000130},
                 {0x228, self + 0x134, 0x60000134},
                 {0x6e0, address(image + 0x20230), 0x10020230},
             }}) {
            if (!normalize(words[slot[0] / 4], slot[1], slot[2])) return false;
        }
    }
    reply.fp.status = final.status & 0xffff;
    reply.fp.tags = final.tags & 0xffff;
    std::memcpy(reply.fp.st, final.st, sizeof(reply.fp.st));
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,
        0x61,0xb9,0x42,0x93,0x14,0x38,0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e};
    HMODULE module = map_gog_image(argv[1], 172032, sha);
    if (!module) return 3;
    image = reinterpret_cast<BYTE*>(module);
    reinterpret_cast<void (__cdecl*)()>(image + 0x2cd0)();
    BYTE* call = image + 0x173dc;
    Word relative;
    std::memcpy(&relative, call + 1, 4);
    if (call[0] != 0xe8 || address(call + 5) + relative != address(image + 0x19466)) return 4;
    DWORD protection, ignored;
    if (!VirtualProtect(call, 5, PAGE_EXECUTE_READWRITE, &protection)) return 4;
    relative = reinterpret_cast<Word>(&allocate) - address(call + 5);
    std::memcpy(call + 1, &relative, 4);
    FlushInstructionCache(GetCurrentProcess(), call, 5);
    if (!VirtualProtect(call, 5, protection, &ignored)) return 4;
    for (;;) {
        Request request;
        const auto n = std::fread(&request, 1, sizeof(request), stdin);
        if (!n && std::feof(stdin)) break;
        Reply reply;
        if (n != sizeof(request) || !run(request, reply) ||
            std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) return 5;
    }
    FreeLibrary(module);
    return std::fflush(stdout) ? 6 : 0;
}
