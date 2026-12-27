// ArealMap.dll +21020. The queue and queried interface are controlled here.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);
static std::array<Word, 0x210 / 4> system_object;
static std::array<Word, 0x59 / 4 + 1> system_table;
static std::array<Word, 12> queue_table;
static Word queue_object, queried_object, query_table, target;
static std::array<Word, 5> bucket;
static std::array<Word, 4> entry;
static std::array<Word, 6> input;
static Word queue_calls, query_calls, query_out;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check_at(bool ok, int line) {
    if (ok) return;
    std::fprintf(stderr, "system zone check failed at line %d\n", line);
    std::abort();
}
#define check(ok) check_at((ok), __LINE__)

static Word identity(Word value) {
    if (!value) return 0;
    if (value == ptr(system_object.data())) return 1;
    if (value == ptr(&target)) return 2;
    if (value == ptr(&queried_object)) return 3;
    std::fprintf(stderr, "unexpected pointer %08x\n", value);
    std::abort();
}

static Word __stdcall get_object(Word queue, Word id) {
    check(queue == ptr(&queue_object) && id == input[2]);
    ++queue_calls;
    return input[3] ? ptr(&queried_object) : 0;
}

static Word __fastcall query(Word self, Word iid, Word* out) {
    check(self == ptr(&queried_object) && iid == 0x10 && *out == ptr(system_object.data()));
    ++query_calls;
    if (input[5] == 1) *out = 0;
    if (input[5] == 2) *out = ptr(&target);
    if (input[5] == 3) *out = ptr(&queried_object);
    query_out = identity(*out);
    return input[4];
}

static void run(const BYTE* image) {
    system_object.fill(0xcccccccc);
    system_table.fill(0); queue_table.fill(0); bucket.fill(0); entry.fill(0);
    queue_calls = query_calls = 0; query_out = 0xdeadbeef;
    system_object[0] = ptr(system_table.data());
    system_object[0x14 / 4] = ptr(&queue_object);
    system_table[0x58 / 4] = ptr(image + 0x21070);
    queue_object = ptr(queue_table.data());
    queue_table[0x2c / 4] = ptr(reinterpret_cast<void*>(get_object));
    queried_object = ptr(&query_table);
    query_table = ptr(reinterpret_cast<void*>(query));
    const Word group = 0x1cc / 4;
    system_object[group + 0x10 / 4] = ptr(bucket.data());
    system_object[group + 0x24 / 4] = ptr(bucket.data());
    system_object[group + 0x2c / 4] = system_object[group + 0x30 / 4] = 0;
    bucket[1] = input[1] ? 1 : 0;
    bucket[3] = input[1] ? ptr(entry.data()) : 0xdeadbeef;
    entry[0] = input[0]; entry[1] = input[2];
    const auto old_system = system_object;
    const auto old_table = system_table;
    const auto old_queue = queue_table;
    const auto old_bucket = bucket;
    const auto old_entry = entry;
    using Zone = Word (__stdcall*)(void*, Word);
    const Word result = reinterpret_cast<Zone>(const_cast<BYTE*>(image) + 0x21020)(system_object.data(), input[0]);
    check(system_object == old_system && system_table == old_table && queue_table == old_queue &&
          bucket == old_bucket && entry == old_entry);
    const std::array<Word, 4> reply = {identity(result), queue_calls, query_calls, query_out};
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
    while (true) {
        const size_t n = std::fread(input.data(), 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        check(n == sizeof(input));
        run(reinterpret_cast<const BYTE*>(module));
    }
    check(std::fflush(stdout) == 0);
    return FreeLibrary(module) ? 0 : 4;
}
