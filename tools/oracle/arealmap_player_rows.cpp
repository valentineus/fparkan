// Native x86 ArealMap row construction and destruction through the GOG DLL.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cwchar>
#include <intrin.h>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Row = std::array<Word, 9>;
struct Reply { Word constructor_eax, destructor_eax; Row constructed, destroyed; };
static_assert(sizeof(void*) == 4 && sizeof(Row) == 36 && sizeof(Reply) == 80);
static constexpr Word ImageBase = 0x10000000;
static constexpr Word TestRow = 0x05100008;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check_at(bool ok, int line) {
    if (!ok) {
        std::fprintf(stderr, "failed at line %d\n", line);
        std::fflush(stdout);
        std::abort();
    }
}
#define check(ok) check_at((ok), __LINE__)

static Row normalize(Row row, const BYTE* image) {
    check(row[2] == ptr(image + 0x392f4));
    row[2] = ImageBase + 0x392f4;
    return row;
}

static bool leaves(const BYTE* image, const Row& input, Reply& reply) {
    if (input[5] != 0) return false; // Only a null owned allocation is accepted here.
    using Construct = Word(__fastcall*)(Word*);
    using Destroy = Word(__thiscall*)(Word*);
    const auto construct = reinterpret_cast<Construct>(image + 0x2c8b0);
    const auto destroy = reinterpret_cast<Destroy>(image + 0x58d0);
    Row row = input;
    check(construct(row.data() + 2) == ptr(row.data() + 2));
    reply.constructor_eax = TestRow;
    reply.constructed = normalize(row, image);
    row = input;
    check(destroy(row.data() + 2) == 0);
    reply.destructor_eax = 0;
    reply.destroyed = normalize(row, image);
    return true;
}

static void factory(const BYTE* image) {
    using Create = Word*(__stdcall*)(Word);
    using Destroy = Word(__thiscall*)(Word*);
    using Release = Word(__thiscall*)(Word*, Word);
    const auto create = reinterpret_cast<Create>(GetProcAddress(
        reinterpret_cast<HMODULE>(const_cast<BYTE*>(image)), "CreateArealMap"));
    check(create == reinterpret_cast<Create>(const_cast<BYTE*>(image) + 0x145c0));
    // This argument is borrowed and only stored by the constructor.
    std::array<Word, 4> player{};
    Word* const owner = create(ptr(player.data()));
    check(owner != nullptr && owner[1] == ptr(player.data()));
    check(owner[0] == ptr(image + 0x39130));
    const Word release_slot = *reinterpret_cast<const Word*>(owner[0] + 0x34);
    check(release_slot == ptr(image + 0x2000));
    const auto destroy = reinterpret_cast<Destroy>(const_cast<BYTE*>(image) + 0x58d0);
    for (unsigned group = 0; group < 2; ++group) {
        const unsigned offset = group == 0 ? 0x48 : 0x5c;
        auto* const rows = reinterpret_cast<Word*>(owner[offset / 4]);
        check(rows != nullptr);
        const Word count = owner[(offset - 4) / 4];
        check(count == (group == 0 ? 33u : 129u) && rows[-1] == count);
        std::printf("group=%u capacity=%u active=%u\n", group, count, group == 0 ? 32u : 128u);
        for (Word i = 0; i < count; ++i) {
            const Word* const row = rows + i * 5;
            check(row[0] == ptr(image + 0x392f4));
            if (i < (group == 0 ? 32u : 128u)) {
                check(row[1] == 0 && row[2] == 8 && row[3] != 0 && row[4] == 4);
            } else {
                check(row[1] == 0 && row[2] == 0 && row[3] == 0 && row[4] == 0x10);
            }
        }
        const Word deleted_eax = destroy(rows);
        std::printf("group=%u delete_eax=%08x\n", group, deleted_eax);
        check(rows[1] == 0 && rows[2] == 0 && rows[3] == 0 && rows[4] == 4);
        check(destroy(rows + (count - 1) * 5) == 0);
    }
    const auto release = reinterpret_cast<Release>(release_slot);
    check(release(owner, 1) == ptr(owner));
}

static void array_scenarios(const BYTE* image) {
    using Create = Word*(__stdcall*)(Word);
    using Release = Word(__thiscall*)(Word*, Word);
    using Size = Word(__thiscall*)(Word*, Word);
    using Build = Word(__fastcall*)(Word*, Word, Word*);
    using Replace = Word(__thiscall*)(Word*, Word);
    using RowDelete = Word(__thiscall*)(Word*, Word);
    using Allocate = Word(__cdecl*)(Word);
    using Construct = Word(__fastcall*)(Word*);
    const auto create = reinterpret_cast<Create>(GetProcAddress(
        reinterpret_cast<HMODULE>(const_cast<BYTE*>(image)), "CreateArealMap"));
    check(create == reinterpret_cast<Create>(const_cast<BYTE*>(image) + 0x145c0));
    const auto size = reinterpret_cast<Size>(const_cast<BYTE*>(image) + 0x4990);
    const auto grow = reinterpret_cast<Size>(const_cast<BYTE*>(image) + 0x5900);
    const auto build = reinterpret_cast<Build>(const_cast<BYTE*>(image) + 0x2c4a0);
    const auto replace = reinterpret_cast<Replace>(const_cast<BYTE*>(image) + 0x2bec0);
    const auto destroy = reinterpret_cast<RowDelete>(const_cast<BYTE*>(image) + 0x5860);
    const auto allocate = reinterpret_cast<Allocate>(const_cast<BYTE*>(image) + 0x2e244);
    const auto construct = reinterpret_cast<Construct>(const_cast<BYTE*>(image) + 0x2c8b0);
    std::array<Word, 4> player{};
    Word* const owner = create(ptr(player.data()));
    check(owner && owner[0] == ptr(image + 0x39130));
    const Word release_slot = *reinterpret_cast<const Word*>(owner[0] + 0x34);
    check(release_slot == ptr(image + 0x2000));
    auto* first = reinterpret_cast<Word*>(owner[0x48 / 4]);
    Word* second = first + 5;
    check(first[0] == ptr(image + 0x392f4) && second[0] == first[0]);
    check(size(first, 1) == 1 && size(second, 2) == 2);
    first[4] = 4;
    second[4] = 9;
    auto* first_data = reinterpret_cast<Word*>(first[3]);
    auto* second_data = reinterpret_cast<Word*>(second[3]);
    for (Word i = 0; i < 3; ++i) first_data[i] = 0x11110000u + i;
    for (Word i = 0; i < 6; ++i) second_data[i] = 0x22220000u + i;
    check(*reinterpret_cast<const Word*>(first[0] + 0xc) == ptr(image + 0x4990));
    check(*reinterpret_cast<const Word*>(first[0] + 8) == ptr(image + 0x5900));
    check(*reinterpret_cast<const Word*>(first[0]) == ptr(image + 0x5860));
    Word slot = 0;
    const Word copied = build(&slot, 2, first);
    check(copied == 0 && slot != 0);
    auto* rows = reinterpret_cast<Word*>(slot);
    check(rows[-1] == 2 && rows[3] != rows[8]);
    for (Word i = 0; i < 2; ++i) {
        Word* const row = rows + i * 5;
        check(row[0] == ptr(image + 0x392f4) && row[1] == 1 && row[2] == 5 &&
              row[3] != 0 && row[4] == 4);
        const auto* data = reinterpret_cast<const Word*>(row[3]);
        for (Word j = 0; j < 3; ++j) check(data[j] == 0x11110000u + j);
    }
    std::printf("copy eax=%u cookie=%u size=%u cap=%u step=%u data=%08x,%08x,%08x\n",
                copied, rows[-1], rows[1], rows[2], rows[4],
                reinterpret_cast<Word*>(rows[3])[0], reinterpret_cast<Word*>(rows[3])[1],
                reinterpret_cast<Word*>(rows[3])[2]);
    // Keep the real array cookie and vtable for both deleting calls.
    check(destroy(rows, 2) == slot - 4);
    for (Word i = 0; i < 2; ++i) {
        const Word* row = rows + i * 5;
        check(row[0] == ptr(image + 0x392f4) && row[1] == 0 && row[2] == 0 &&
              row[3] == 0 && row[4] == 4);
    }
    check(destroy(rows, 3) == slot - 4);
    for (Word count : {33u, 129u}) {
        slot = 0;
        const Word eax = build(&slot, count, nullptr);
        check(eax == count && slot != 0);
        rows = reinterpret_cast<Word*>(slot);
        check(rows[-1] == count);
        for (Word i = 0; i < count; ++i) {
            const Word* row = rows + i * 5;
            check(row[0] == ptr(image + 0x392f4) && row[1] == 0 && row[2] == 0 &&
                  row[3] == 0 && row[4] == 16);
        }
        check(destroy(rows, 3) == slot - 4);
        std::printf("empty count=%u eax=%u\n", count, eax);
    }
    for (Word count : {0u, 0xffffffffu}) {
        slot = 0;
        const Word seh = __readfsdword(0);
        const Word eax = build(&slot, count, nullptr);
        check(slot == 0 && eax == seh);
        std::printf("nonpositive count=%08x eax=seh\n", count);
    }
    const Word grown = grow(second, 3);
    check(grown == 12 && second[1] == 3 && second[2] == 12 && second[3] && second[4] == 9);
    const Word cleared = grow(second, static_cast<Word>(-9));
    check(cleared == 0 && second[1] == static_cast<Word>(-9) && second[2] == 0 &&
          second[3] == 0 && second[4] == 9);
    std::printf("grow eax=%u clear=%u size=%08x cap=%u step=%u\n",
                grown, cleared, second[1], second[2], second[4]);

    const Word single = allocate(0x14);
    check(single != 0);
    auto* const row = reinterpret_cast<Word*>(single);
    check(construct(row) == single);
    check(size(row, 1) == 17 && row[1] == 1 && row[2] == 17 && row[3] != 0);
    check(destroy(row, 0) == single && row[1] == 0 && row[2] == 0 && row[3] == 0);
    check(destroy(row, 1) == single);
    std::printf("single flags=0,1 return=this\n");

    for (Word offset : {0x3cu, 0x50u}) {
        Word* const container = owner + offset / 4;
        const Word old_size = container[1], old_capacity = container[2], step = container[4];
        auto* const old_rows = reinterpret_cast<Word*>(container[3]);
        check(old_rows && old_rows[0] == ptr(image + 0x392f4));
        const Word eax = replace(container, 3);
        check(container[1] == 3 && container[2] == step + 3 && container[3] != 0 &&
              container[4] == step);
        rows = reinterpret_cast<Word*>(container[3]);
        check(rows[-1] == step + 3);
        for (Word i = 0; i < rows[-1]; ++i) {
            const Word* r = rows + i * 5;
            check(r[0] == ptr(image + 0x392f4) && r[1] == 0 && r[2] == 0 &&
                  r[3] == 0 && r[4] == 16);
        }
        std::printf("replace offset=%02x old=%u,%u step=%u new=%u,%u eax=%u\n",
                    offset, old_size, old_capacity, step, container[1], container[2], eax);
    }
    const auto release = reinterpret_cast<Release>(release_slot);
    check(release(owner, 1) == ptr(owner));
}

static int array_copy_stdio(const BYTE* image) {
    using Size = Word(__thiscall*)(Word*, Word);
    using RowDelete = Word(__thiscall*)(Word*, Word);
    using Construct = Word(__fastcall*)(Word*);
    using Build = Word(__fastcall*)(Word*, Word, Word*);
    const auto size = reinterpret_cast<Size>(const_cast<BYTE*>(image) + 0x4990);
    const auto grow = reinterpret_cast<Size>(const_cast<BYTE*>(image) + 0x5900);
    const auto destroy = reinterpret_cast<RowDelete>(const_cast<BYTE*>(image) + 0x5860);
    const auto construct = reinterpret_cast<Construct>(const_cast<BYTE*>(image) + 0x2c8b0);
    const auto build = reinterpret_cast<Build>(const_cast<BYTE*>(image) + 0x2c4a0);
    check(_setmode(_fileno(stdin), _O_BINARY) != -1);
    check(_setmode(_fileno(stdout), _O_BINARY) != -1);
    for (;;) {
        std::array<Word, 8> request{};
        const size_t n = std::fread(request.data(), 1, sizeof(request), stdin);
        if (n == 0 && std::feof(stdin)) return 0;
        if (n != sizeof(request)) return 5;
        const Word count = request[0], source = request[1];
        if (count > 8 || source > 1 || request[2] > 8 || request[3] > 8 ||
            request[4] > 8 || request[5] > 8) return 6;
        std::array<Word, 10> source_rows{};
        for (Word r = 0; r < 2; ++r) {
            Word* const row = source_rows.data() + r * 5;
            check(construct(row) == ptr(row));
            check(grow(row, 8 - 16u) == 8);
            row[4] = request[3 + r * 2];
            check(size(row, request[2 + r * 2]) == request[2 + r * 2]);
            auto* data = reinterpret_cast<Word*>(row[3]);
            check(data != nullptr);
            for (Word i = 0; i < 24; ++i) data[i] = request[6 + r] ^ i;
        }
        Word slot = 0;
        const Word seh = __readfsdword(0);
        const Word eax = build(&slot, count, source ? source_rows.data() : nullptr);
        // The 0-count path returns the caller's SEH chain, whose address is local.
        if (count == 0) check(eax == seh && slot == 0);
        std::array<Word, 3 + 8 * 29> result{};
        result[0] = count ? eax : 0xf5f5f5f5u;
        result[1] = count;
        result[2] = slot != 0 ? 1u : 0u;
        if (count) {
            auto* rows = reinterpret_cast<Word*>(slot);
            check(rows[-1] == count);
            for (Word r = 0; r < count; ++r) {
                const Word* row = rows + r * 5;
                check(row[0] == ptr(image + 0x392f4));
                Word* out = result.data() + 3 + r * 29;
                out[0] = 0x100392f4;
                out[1] = row[1]; out[2] = row[2]; out[3] = row[3] != 0 ? 1u : 0u; out[4] = row[4];
                if (row[1]) {
                    check(row[1] <= 8 && row[3] != 0);
                    const auto* data = reinterpret_cast<const Word*>(row[3]);
                    for (Word i = 0; i < row[1] * 3; ++i) out[5 + i] = data[i];
                }
            }
            const Word base = slot - 4;
            const Word delete_slot = *reinterpret_cast<const Word*>(rows[0]);
            check(delete_slot == ptr(image + 0x5860));
            check(reinterpret_cast<RowDelete>(delete_slot)(rows, 3) == base);
        }
        for (Word r = 0; r < 2; ++r) {
            Word* row = source_rows.data() + r * 5;
            const auto* data = reinterpret_cast<const Word*>(row[3]);
            for (Word i = 0; i < 24; ++i) check(data[i] == (request[6 + r] ^ i));
            check(destroy(row, 0) == ptr(row));
        }
        if (std::fwrite(result.data(), sizeof(result), 1, stdout) != 1) return 7;
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 2;
    const bool inspect = std::wcscmp(argv[2], L"--factory") == 0;
    const bool arrays = std::wcscmp(argv[2], L"--array-scenarios") == 0;
    const bool copies = std::wcscmp(argv[2], L"--array-copy-stdio") == 0;
    if (!inspect && !arrays && !copies && std::wcscmp(argv[2], L"--stdio") != 0) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea
    };
    std::vector<wchar_t> path;
    const HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    if (!file) return 3;
    const HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    const DWORD error = GetLastError();
    CloseHandle(file);
    if (!module) { std::fprintf(stderr, "ArealMap.dll: loader error %lu\n", error); return 4; }
    const auto* image = reinterpret_cast<const BYTE*>(module);
    if (copies) {
        const int result = array_copy_stdio(image);
        if (result != 0) return result;
    }
    else if (inspect) factory(image);
    else if (arrays) array_scenarios(image);
    else {
        check(_setmode(_fileno(stdin), _O_BINARY) != -1);
        check(_setmode(_fileno(stdout), _O_BINARY) != -1);
        for (;;) {
            Row input{};
            const size_t n = std::fread(&input, 1, sizeof(input), stdin);
            if (n == 0 && std::feof(stdin)) break;
            if (n != sizeof(input)) return 5;
            Reply output{};
            if (!leaves(image, input, output)) return 6;
            if (std::fwrite(&output, sizeof(output), 1, stdout) != 1) return 7;
        }
    }
    return FreeLibrary(module) ? 0 : 8;
}
