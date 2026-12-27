// ArealMap.dll +2b250 and +21070. The two bucket arrays are distinct.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Entry = std::array<Word, 4>;
using Entries = std::array<Entry, 4>;
static_assert(sizeof(void*) == 4 && sizeof(Entry) == 16);
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok) { if (!ok) std::abort(); }

static Word identify(Word result, const Entries& high, const Entries& low) {
    if (!result) return 0;
    for (Word i = 0; i < 4; ++i) {
        if (result == ptr(&high[i])) return 0x100 + i;
        if (result == ptr(&low[i])) return 0x200 + i;
    }
    std::abort();
}

static void run(const BYTE* image, const std::array<Word, 21>& input) {
    std::array<Word, 0x210 / 4> system;
    system.fill(0xcccccccc);
    std::array<Word, 5> high_bucket, low_bucket;
    high_bucket.fill(0xaaaaaaaa); low_bucket.fill(0xbbbbbbbb);
    Entries high{}, low{};
    for (Word i = 0; i < 4; ++i) {
        high[i] = {input[5 + i], input[9 + i], 0x11110000 + i, 0x22220000 + i};
        low[i] = {input[13 + i], input[17 + i], 0x33330000 + i, 0x44440000 + i};
    }
    high_bucket[1] = input[3]; low_bucket[1] = input[4];
    high_bucket[3] = static_cast<std::int32_t>(input[3]) > 0 ? ptr(high.data()) : 0xdeadbeef;
    low_bucket[3] = static_cast<std::int32_t>(input[4]) > 0 ? ptr(low.data()) : 0xdeadbeef;
    const Word group = 0x1cc / 4;
    system[group + 0x10 / 4] = ptr(high_bucket.data()) - ((input[1] & input[0]) * 0x14);
    system[group + 0x24 / 4] = ptr(low_bucket.data()) - ((input[2] & input[0]) * 0x14);
    system[group + 0x2c / 4] = input[1];
    system[group + 0x30 / 4] = input[2];
    const auto old_system = system;
    const auto old_hb = high_bucket, old_lb = low_bucket;
    const auto old_high = high, old_low = low;
    using Lookup = Word (__thiscall*)(void*, Word);
    using Value = Word (__stdcall*)(void*, Word);
    const Word entry = reinterpret_cast<Lookup>(const_cast<BYTE*>(image) + 0x2b250)(
        system.data() + group, input[0]);
    const Word value = reinterpret_cast<Value>(const_cast<BYTE*>(image) + 0x21070)(
        system.data(), input[0]);
    check(system == old_system && high_bucket == old_hb && low_bucket == old_lb && high == old_high && low == old_low);
    const std::array<Word, 2> reply = {identify(entry, high, low), value};
    check(std::fwrite(reply.data(), sizeof(reply), 1, stdout) == 1);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea};
    HMODULE module = map_gog_image(argv[1], 294912, sha);
    if (!module) return 3;
    check(_setmode(_fileno(stdin), _O_BINARY) != -1 && _setmode(_fileno(stdout), _O_BINARY) != -1);
    std::array<Word, 21> input;
    while (true) {
        const size_t n = std::fread(input.data(), 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        check(n == sizeof(input));
        check(static_cast<std::int32_t>(input[3]) <= 4 && static_cast<std::int32_t>(input[4]) <= 4);
        run(reinterpret_cast<const BYTE*>(module), input);
    }
    check(std::fflush(stdout) == 0);
    return FreeLibrary(module) ? 0 : 4;
}
