// Exercise the offline Net owner through the original stop and release slots.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <bit>
#include <cstdint>
#include <cstdio>
#include <cstring>

using Word = std::uint32_t;
using Get = Word* (WINAPI*)(Word);
using Create = Word* (WINAPI*)(Word, Word);
using Method = Word (__thiscall*)(Word*);
using Setup = void (__thiscall*)(Word*, Word, Word, Word, Word);
static_assert(sizeof(void*) == sizeof(Word));

#define CHECK(condition) do { if (!(condition)) { \
    std::fprintf(stderr, "check failed at %d: %s\n", __LINE__, #condition); return 2; \
} } while (false)

int wmain(int argc, wchar_t** argv) {
    CHECK(argc == 2);
    HMODULE module = LoadLibraryExW(argv[1], nullptr,
        LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    CHECK(module != nullptr);
    Word image = std::bit_cast<Word>(module);
    auto get = std::bit_cast<Get>(GetProcAddress(module, "GetNetworkInterface"));
    auto create = std::bit_cast<Create>(GetProcAddress(module, "CreateNetworkInstance"));
    CHECK(std::bit_cast<Word>(get) == image + 0x78c0);
    CHECK(std::bit_cast<Word>(create) == image + 0x7820);
    CHECK(get(0) == nullptr);
    Word* owner = create(0, 0);
    CHECK(owner && get(0) == owner && owner[0] == image + 0xe6d8);
    auto table = std::bit_cast<const Word*>(owner[0]);
    CHECK(table[1] == image + 0x4d90 && table[2] == image + 0x4ad0);
    CHECK(table[0x54 / 4] == image + 0x4eb0);
    auto setup = std::bit_cast<Setup>(table[2]);
    auto stop = std::bit_cast<Method>(table[0x54 / 4]);
    auto release = std::bit_cast<Method>(table[1]);
    setup(owner, 0, 0, 0, 0);
    Word nested = owner[0x384c / 4];
    auto head = std::bit_cast<const Word*>(nested);
    CHECK(head && head[0] == nested && head[1] == nested);
    CHECK(owner[0x3858 / 4] == UINT32_MAX);
    for (unsigned i = 0; i != 2; ++i) {
        (void)stop(owner);
        CHECK(get(0) == owner && owner[0] == image + 0xe6d8);
        CHECK(owner[0x384c / 4] == nested && head[0] == nested && head[1] == nested);
        CHECK(owner[0x3850 / 4] == 0 && owner[0x3854 / 4] == 0);
        CHECK(owner[0x383c / 4] == 0 && owner[0x3840 / 4] == UINT32_MAX);
        std::printf("stop=%u owner_retained=1 nested_retained=1 count=0 player=ffffffff\n", i + 1);
    }
    CHECK(release(owner) == 0 && get(0) == nullptr);
    std::puts("release=0 owner_unregistered=1");
    CHECK(FreeLibrary(module));
    return 0;
}
