// Ngi32.dll +0x45b0, run in an isolated x86 process. The original file is read only.
#include "gog_image.h"
#include <intrin.h>
#include <immintrin.h>
#include <cstdint>
#include <cstdio>

static_assert(sizeof(void*) == 4, "x86 ABI required");
using Clock = std::uint64_t (__cdecl*)();

static std::uint64_t ordered_tsc() {
    // The target uses bare RDTSC. Fences here only bound its observation.
    _mm_lfence();
    const auto ticks = __rdtsc();
    _mm_lfence();
    return ticks;
}

static std::uint64_t qpc() {
    LARGE_INTEGER value{};
    if (!QueryPerformanceCounter(&value)) return 0;
    return static_cast<std::uint64_t>(value.QuadPart);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xba, 0xb9, 0x84, 0x0d, 0x94, 0xf4, 0xe4, 0xe7,
        0x4f, 0xfc, 0x26, 0x67, 0x77, 0x24, 0xfa, 0x89,
        0x6c, 0xf4, 0x82, 0x38, 0x45, 0x50, 0x4d, 0x09,
        0xa9, 0xe0, 0x25, 0xf8, 0x00, 0x16, 0xed, 0xf5
    };
    std::vector<wchar_t> absolute;
    const HANDLE file = open_gog_image(argv[1], 253952, sha, absolute);
    if (!file) return 3;
    const HMODULE module = LoadLibraryExW(absolute.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!module) return 4;
    const auto base = reinterpret_cast<BYTE*>(module);
    const auto clock = reinterpret_cast<Clock>(GetProcAddress(module, MAKEINTRESOURCEA(52)));
    if (reinterpret_cast<BYTE*>(clock) != base + 0x45b0) return 5;

    SYSTEM_INFO info{};
    GetSystemInfo(&info);
    auto* features = reinterpret_cast<DWORD*>(base + 0x3a158);
    MEMORY_BASIC_INFORMATION memory{};
    if (!VirtualQuery(features, &memory, sizeof(memory)) ||
        (memory.Protect & 0xff) != PAGE_READWRITE) return 6;
    const DWORD original = *features;
    std::printf("system_type=%lu architecture=%u initial_features=%08lx\n",
                info.dwProcessorType, info.wProcessorArchitecture, original);
    if (((original & 0x20000) != 0) != (info.dwProcessorType == 586)) return 7;

    unsigned checked = 0;
    for (unsigned mode = 0; mode != 2; ++mode) {
        *features = (original & ~DWORD{0x20000}) | (mode ? DWORD{0x20000} : 0);
        for (unsigned i = 0; i != 32; ++i) {
            const auto before = mode ? ordered_tsc() : qpc();
            const auto value = clock();
            const auto after = mode ? ordered_tsc() : qpc();
            if (!before || value < before || value > after) {
                *features = original;
                std::printf("mode=%u sample=%u before=%llu value=%llu after=%llu FAIL\n",
                            mode, i, before, value, after);
                return 8;
            }
            ++checked;
        }
    }
    *features = original;
    FreeLibrary(module);
    std::printf("clock_rva=000045b0 ordinal=52 qpc=32/32 rdtsc=32/32 checked=%u\n", checked);
    return 0;
}
