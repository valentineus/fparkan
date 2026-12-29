// Isolated World3D stdCloseGame suffix 0x144a8, with 0x13680 interposed.
// Build with the MSVC x86 compiler. No game files are modified.
#include <windows.h>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>

using Word = std::uint32_t;
using Image = unsigned char*;
static_assert(sizeof(void*) == 4);
static Image world;
static Word entry, saved_sp, result, observed, calls;

static void check(bool condition, const char* name) {
    if (!condition) {
        std::fprintf(stderr, "failed %s\n", name);
        std::exit(2);
    }
}

static Word& word(Word offset) { return *reinterpret_cast<Word*>(world + offset); }

static void __cdecl close_13680() {
    ++calls;
    observed = word(0x2a470);
}

static void invoke_suffix() {
    __asm {
        mov saved_sp, esp
        push offset done
        push ebx
        push esi
        push edi
        push ebp
        xor ebx, ebx
        mov ebp, 0ffffffffh
        call jump_to_entry
        int 3
    jump_to_entry:
        add esp, 4
        mov eax, entry
        jmp eax
    done:
        mov result, eax
        sub saved_sp, esp
    }
    check(saved_sp == 0, "stack balance");
}

int main(int argc, char** argv) {
    check(argc == 2, "World3D.dll path");
    world = reinterpret_cast<Image>(LoadLibraryExA(argv[1], nullptr, DONT_RESOLVE_DLL_REFERENCES));
    check(world != nullptr, "LoadLibraryExA");
    check(world[0x144a8] == 0xa1 && world[0x144bc] == 0xe8 && world[0x14556] == 0xc3,
          "instruction boundaries");
    check(word(0x795184) == 0 && word(0x7951a4) == 0 && word(0x795284) == 0 &&
          word(0x7951cc) == 0, "empty suffix state");
    DWORD old, ignored;
    check(VirtualProtect(world + 0x144bd, 4, PAGE_EXECUTE_READWRITE, &old), "protect call");
    word(0x144bd) = static_cast<Word>(reinterpret_cast<std::uintptr_t>(&close_13680)) -
                    static_cast<Word>(reinterpret_cast<std::uintptr_t>(world + 0x144c1));
    check(VirtualProtect(world + 0x144bd, 4, old, &ignored), "restore call");
    check(FlushInstructionCache(GetCurrentProcess(), world + 0x144bc, 5), "flush call");
    entry = static_cast<Word>(reinterpret_cast<std::uintptr_t>(world + 0x144a8));
    const Word inputs[] = {0xffffffff, 0, 1, 2, 3, 0x80000000, 0xfffffffe};
    for (Word input : inputs) {
        word(0x2a470) = input;
        calls = 0;
        observed = 0;
        invoke_suffix();
        check(calls == 1 && observed == word(0x2a470), "close call ordering");
        std::printf("M %08x %08x %08x %u %08x\n", input, word(0x2a470), observed, calls, result);
    }
    std::puts("OK");
    return 0;
}
