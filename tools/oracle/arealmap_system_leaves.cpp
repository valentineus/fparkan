// ArealMap.dll RVAs 0x20300 and 0x24af0.
// Build with x86 MSVC /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32.
// stdin packets are operation, input EAX and 16 owner words.
// stdout packets are returned EAX and the 16 resulting owner words.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
struct FpuState { Word cw, sw, tw, pointers[4]; BYTE st[8][10]; };
static_assert(sizeof(FpuState) == 108 && sizeof(void*) == 4);
using Count = Word (__stdcall*)(const Word*);

static void check(bool ok) { if (!ok) std::abort(); }

static void check_fpu(const FpuState& before, const FpuState& after) {
    check((before.cw & 0xffff) == (after.cw & 0xffff));
    check((before.sw & 0xffff) == (after.sw & 0xffff));
    check((before.tw & 0xffff) == (after.tw & 0xffff));
    check(std::memcmp(before.st, after.st, sizeof(before.st)) == 0);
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
    const BYTE* image = reinterpret_cast<const BYTE*>(module);
    const auto count = reinterpret_cast<Count>(image + 0x20300);
    const BYTE* finalize = image + 0x24af0;
    check(*finalize == 0xc3);
    check(_setmode(_fileno(stdin), _O_BINARY) != -1);
    check(_setmode(_fileno(stdout), _O_BINARY) != -1);

    std::array<Word, 18> request;
    while (true) {
        const size_t read = std::fread(request.data(), sizeof(Word), request.size(), stdin);
        if (read == 0 && std::feof(stdin)) break;
        check(read == request.size() && request[0] <= 1);
        std::array<Word, 16> owner;
        std::memcpy(owner.data(), request.data() + 2, sizeof(owner));
        const Word* object = owner.data();
        const Word input_eax = request[1];
        FpuState before{}, after{};
        const unsigned short control = 0x007f;
        __asm { fninit }
        __asm { fldcw control }
        __asm { fld1 }
        __asm { fnsave before }
        std::memset(before.st + 1, 0, 70);
        Word returned;
        if (request[0] == 0) {
            __asm {
                frstor before
                push object
                call count
                mov returned, eax
                fnsave after
            }
        } else {
            Word ecx_after, edx_after;
            __asm {
                frstor before
                mov ecx, object
                mov edx, 0xa5a5a5a5
                mov eax, input_eax
                call finalize
                mov returned, eax
                mov ecx_after, ecx
                mov edx_after, edx
                fnsave after
            }
            check(ecx_after == reinterpret_cast<Word>(object) && edx_after == 0xa5a5a5a5);
        }
        check_fpu(before, after);
        check(std::fwrite(&returned, sizeof(returned), 1, stdout) == 1);
        check(std::fwrite(owner.data(), sizeof(Word), owner.size(), stdout) == owner.size());
    }
    check(std::fflush(stdout) == 0);
    return FreeLibrary(module) ? 0 : 5;
}
