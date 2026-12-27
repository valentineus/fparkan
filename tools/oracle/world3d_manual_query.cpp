// World3D MAN queries EC40 and B1F0. Build with MSVC x86 /O2 /W4 /WX /MT.
// Run in the GOG root with the full World3D.dll path as argv[1].
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Create = BYTE* (__stdcall*)(const char*, const char*, void*);

template<class T> static T read(const BYTE* memory, std::size_t offset) {
    T value;
    std::memcpy(&value, memory + offset, sizeof(value));
    return value;
}

template<class T> static void write(BYTE* memory, std::size_t offset, T value) {
    std::memcpy(memory + offset, &value, sizeof(value));
}

// The selector is in EDX, this in ECX, and the output is the stack argument.
// Both EAX and EDX are captured after the callee's RET 4.
static __declspec(naked) void __cdecl invoke(Word, BYTE*, Word, Word*, Word*) {
    __asm {
        mov ecx, [esp + 8]
        mov edx, [esp + 0ch]
        push dword ptr [esp + 10h]
        call dword ptr [esp + 8]
        mov ecx, [esp + 14h]
        mov [ecx], eax
        mov [ecx + 4], edx
        ret
    }
}

static bool run(BYTE* world) {
    const auto create = reinterpret_cast<Create>(world + 0xb230);
    BYTE* const a = create(nullptr, "hero.tbl", nullptr);
    BYTE* const b = create(nullptr, "m1.tbl", nullptr);
    if (!a || !b || a == b) return false;
    BYTE* const owner_a = a - 4;
    BYTE* const owner_b = b - 4;
    if (read<BYTE*>(owner_a, 0) != world + 0x20b14 ||
        read<BYTE*>(owner_b, 0) != world + 0x20b14 ||
        read<BYTE*>(read<BYTE*>(a, 0), 0) != world + 0xb1f0 ||
        read<BYTE*>(read<BYTE*>(b, 0), 0) != world + 0xb1f0) return false;
    const auto original_outer = read<BYTE*>(owner_a, 8);
    bool ok = true;
    while (ok) {
        std::array<Word, 3> input{}; // mode, selector, initial output
        const auto count = std::fread(input.data(), 1, sizeof(input), stdin);
        if (!count && std::feof(stdin)) break;
        if (count != sizeof(input) || input[0] > 2) { ok = false; break; }
        Word output = input[2];
        std::array<Word, 3> result{}; // EAX, EDX, output
        write(owner_a, 8, input[0] == 2 ? b : static_cast<BYTE*>(nullptr));
        invoke(input[0] == 0 ? reinterpret_cast<Word>(world + 0xb1f0)
                             : reinterpret_cast<Word>(world + 0xec40),
               input[0] == 0 ? a : owner_a, input[1], &output, result.data());
        if (input[1] == 0) {
            if (result[1] != reinterpret_cast<Word>(&output)) { ok = false; break; }
            result[1] = 0x3000; // normalize the address of the output word
        }
        if (input[1] == 0 || input[1] == 0x19) {
            BYTE* const expected = input[0] == 2 ? owner_b : owner_a;
            if (output != reinterpret_cast<Word>(expected)) { ok = false; break; }
            result[2] = input[0] == 2 ? 0x2000 : 0x1000;
        } else {
            result[2] = output;
        }
        ok = std::fwrite(result.data(), 1, sizeof(result), stdout) == sizeof(result);
    }
    write(owner_a, 8, original_outer);
    return ok;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 1;
    constexpr std::array<BYTE, 32> sha{
        0x17,0xe4,0xa3,0x08,0x9b,0x25,0x83,0xa8,0xcf,0x23,0x56,0xc9,0xdb,0x03,0x90,0xb1,
        0xab,0xa1,0x38,0x35,0x6a,0x09,0x13,0x0d,0x79,0xb4,0xe7,0xe4,0x79,0x1d,0xa6,0x1e,
    };
    std::vector<wchar_t> absolute;
    const HANDLE file = open_gog_image(argv[1], 208896, sha, absolute);
    if (!file) return 2;
    SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
    bool ok = _setmode(_fileno(stdin), _O_BINARY) >= 0 &&
              _setmode(_fileno(stdout), _O_BINARY) >= 0;
    const HMODULE module = ok ? LoadLibraryExW(absolute.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH) : nullptr;
    if (!module) ok = false;
    if (ok) ok = run(reinterpret_cast<BYTE*>(module));
    if (module) FreeLibrary(module);
    CloseHandle(file);
    return !ok || std::fflush(stdout) ? 3 : 0;
}
