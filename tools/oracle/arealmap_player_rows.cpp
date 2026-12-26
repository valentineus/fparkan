// Native x86 ArealMap row construction and destruction through the GOG DLL.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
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

static void owner_scenarios(const BYTE* image) {
    using Vector = Word(__fastcall*)(Word*);
    using Construct = Word(__thiscall*)(Word*, Word);
    using Destroy = void(__thiscall*)(Word*);
    using Release = Word(__thiscall*)(Word*, Word);
    using Create = Word*(__stdcall*)(Word);
    using Grow = Word(__thiscall*)(Word*, Word);
    const auto vector_ctor = reinterpret_cast<Vector>(const_cast<BYTE*>(image) + 0x2b720);
    const auto vector_dtor = reinterpret_cast<Vector>(const_cast<BYTE*>(image) + 0x2b820);
    const auto construct = reinterpret_cast<Construct>(const_cast<BYTE*>(image) + 0x1010);
    const auto destroy = reinterpret_cast<Destroy>(const_cast<BYTE*>(image) + 0x1140);
    const auto release = reinterpret_cast<Release>(const_cast<BYTE*>(image) + 0x2000);
    const auto grow = reinterpret_cast<Grow>(const_cast<BYTE*>(image) + 0x42d0);
    const auto create = reinterpret_cast<Create>(GetProcAddress(
        reinterpret_cast<HMODULE>(const_cast<BYTE*>(image)), "CreateArealMap"));
    check(create == reinterpret_cast<Create>(const_cast<BYTE*>(image) + 0x145c0));
    constexpr Word guard = 0xa55a563c;
    std::array<Word, 19> vector;
    vector.fill(guard);
    Word* const manager = vector.data() + 2;
    check(vector_ctor(manager) == ptr(manager));
    check(manager[0] == ptr(image + 0x39bc0));
    for (Word group = 0; group < 2; ++group) {
        const Word active = group ? 128u : 32u;
        const Word* const container = manager + (group ? 6 : 1);
        check(container[0] == ptr(image + 0x39bc4) && container[1] == active &&
              container[2] == active + 1 && container[4] == 1);
        const auto* const rows = reinterpret_cast<const Word*>(container[3]);
        check(rows && rows[-1] == active + 1);
        for (Word i = 0; i <= active; ++i) {
            const Word* row = rows + i * 5;
            check(row[0] == ptr(image + 0x392f4) && row[1] == 0);
            if (i < active) check(row[2] == 8 && row[3] != 0 && row[4] == 4);
            else check(row[2] == 0 && row[3] == 0 && row[4] == 16);
        }
    }
    check(manager[11] == 31 && manager[12] == 127 && manager[13] == 0 && manager[14] == 0);
    const Word first_cookie = manager[4] - 4;
    check(vector_dtor(manager) == first_cookie);
    check(manager[2] == 0 && manager[3] == 0 && manager[4] == 0 && manager[5] == 1);
    check(manager[7] == 0 && manager[8] == 0 && manager[9] == 0 && manager[10] == 1);
    check(vector[0] == guard && vector[1] == guard && vector[17] == guard && vector[18] == guard);
    std::printf("vector rows=32,128 capacities=33,129 step=1 active_step=4,8 last_step=16 maxima=31,127\n");
    using ClearGroup = void(__thiscall*)(Word*);
    const auto clear_group = reinterpret_cast<ClearGroup>(const_cast<BYTE*>(image) + 0x2bb40);
    for (Word retained = 0; retained < 4; ++retained) {
        vector.fill(guard);
        check(vector_ctor(manager) == ptr(manager));
        const Word first = manager[4] - 4, second = manager[9] - 4;
        if (!(retained & 1)) clear_group(manager + 1);
        if (!(retained & 2)) clear_group(manager + 6);
        const Word seh = __readfsdword(0);
        const Word eax = vector_dtor(manager);
        check(eax == (retained & 1 ? first : retained & 2 ? second : seh));
        check(manager[2] == 0 && manager[3] == 0 && manager[4] == 0);
        check(manager[7] == 0 && manager[8] == 0 && manager[9] == 0);
    }
    std::printf("vector release first=1,0 second=1,0 eax=first,second,seh\n");

    auto* const counters = reinterpret_cast<Word*>(const_cast<BYTE*>(image) + 0x42d7c);
    std::array<Word, 4> player{};
    std::array<Word, 45> storage;
    storage.fill(guard);
    Word* const owner = storage.data() + 2;
    for (Word mode = 0; mode < 3; ++mode) {
        const std::array<Word, 3> before = {counters[0], counters[1], counters[2]};
        Word* current = owner;
        if (mode < 2) check(construct(owner, ptr(player.data())) == ptr(owner));
        else current = create(ptr(player.data()));
        check(current && current[0] == ptr(image + 0x39130) && current[1] == ptr(player.data()));
        check(current[3] == 0 && current[0x9c / 4] == 0 && current[0xa0 / 4] == 0x002e002e);
        check(counters[0] == before[0] + 1 && counters[1] == before[1] + 1 &&
              counters[2] == (before[2] < counters[1] ? counters[1] : before[2]));
        for (Word offset : {0x74u, 0x88u}) {
            Word* group = current + offset / 4;
            check(group[0] == ptr(image + 0x39168) && group[1] == 0 &&
                  group[2] == 24 && group[3] != 0 && group[4] == 8);
        }
        if (mode == 0) {
            Word* group = current + 0x74 / 4;
            check(grow(group, static_cast<Word>(-8)) == 0);
            check(group[1] == static_cast<Word>(-8) && group[2] == 0 && group[3] == 0);
            check(grow(group, 2) == 10 && group[1] == 2 && group[2] == 10 && group[3] != 0);
        }
        current[3] = 0x87654321; // The system map is borrowed.
        if (mode == 0) destroy(current);
        else if (mode == 1) check(release(current, 0) == ptr(current));
        else {
            const Word slot = *reinterpret_cast<const Word*>(current[0] + 0x34);
            check(slot == ptr(image + 0x2000));
            check(reinterpret_cast<Release>(slot)(current, 1) == ptr(current));
        }
        check(counters[0] == before[0] + 1 && counters[1] == before[1]);
        if (mode < 2) {
            check(current[3] == 0);
            check(storage[0] == guard && storage[1] == guard && storage[43] == guard && storage[44] == guard);
        }
        std::printf("owner mode=%u counters=total+1,live+1,-1 max=unsigned groups=24,24 system=borrowed\n", mode);
    }
}

static void event_scenarios(const BYTE* image) {
    using Build = Word(__fastcall*)(Word*, Word, Word*);
    using Size = Word(__thiscall*)(Word*, Word);
    using Delete = Word(__thiscall*)(Word*, Word);
    using Raw = Word(__fastcall*)(Word*, Word, Word*);
    using Free = void(__cdecl*)(Word);
    using Create = Word*(__stdcall*)(Word);
    const auto build = reinterpret_cast<Build>(const_cast<BYTE*>(image) + 0x2950);
    const auto size = reinterpret_cast<Size>(const_cast<BYTE*>(image) + 0x4990);
    const auto del = reinterpret_cast<Delete>(const_cast<BYTE*>(image) + 0x6c20);
    const auto raw = reinterpret_cast<Raw>(const_cast<BYTE*>(image) + 0x3040);
    const auto bytes = reinterpret_cast<Size>(const_cast<BYTE*>(image) + 0x25e0);
    const auto free_raw = reinterpret_cast<Free>(const_cast<BYTE*>(image) + 0x2e1ce);
    Word source_slot = 0;
    check(build(&source_slot, 2, nullptr) == 2);
    auto* source = reinterpret_cast<Word*>(source_slot);
    for (Word r = 0; r < 2; ++r) {
        Word* row = source + r * 21;
        for (Word i = 0; i < 10; ++i) row[1 + i] = (r ? 0x22220000u : 0x11110000u) + i;
        for (Word g = 0; g < 2; ++g) {
            Word* group = row + (g ? 16 : 11);
            const Word n = r ? (g ? 1u : 2u) : (g ? 2u : 1u);
            const Word step = r ? (g ? 5u : 4u) : (g ? 3u : 2u);
            group[4] = step;
            check(size(group, n) == n + step);
            auto* data = reinterpret_cast<Word*>(group[3]);
            for (Word i = 0; i < n * 10; ++i) data[i] = (r ? 0x22220100u : 0x11110100u) + i;
        }
    }
    Word dest_slot = 0;
    const Word eax = build(&dest_slot, 3, source);
    check(eax == 0);
    auto* dest = reinterpret_cast<Word*>(dest_slot);
    check(dest[-1] == 3);
    for (Word r = 0; r < 3; ++r) {
        Word* row = dest + r * 21;
        check(row[0] == ptr(image + 0x391ec));
        for (Word i = 1; i <= 10; ++i) check(row[i] == source[i]);
        for (Word g = 0; g < 2; ++g) {
            Word* group = row + (g ? 16 : 11);
            Word* original = source + (g ? 16 : 11);
            check(group[1] == original[1] && group[2] == original[1] + original[4] && group[4] == original[4]);
            auto* data = reinterpret_cast<Word*>(group[3]);
            auto* from = reinterpret_cast<Word*>(original[3]);
            for (Word i = 0; i < group[1] * 10; ++i) check(data[i] == from[i]);
        }
    }
    check(del(dest, 2) == dest_slot - 4 && del(dest, 3) == dest_slot - 4);
    check(del(source, 3) == source_slot - 4);
    std::printf("event copy eax=0 count=3 payload=first groups=1,3,2;2,5,3\n");
    std::array<Word, 10> payload{};
    Word raw_slot = 0;
    const Word end = raw(&raw_slot, 2, payload.data());
    check(end == raw_slot + 80);
    for (Word i = 0; i < 20; ++i) check(reinterpret_cast<Word*>(raw_slot)[i] == 0);
    free_raw(raw_slot);
    std::printf("raw copy count=2 eax=end data=10\n");
    std::array<Word, 5> group = {ptr(image + 0x39180), 0, 0, 0, 8};
    const Word allocated = bytes(group.data(), 3);
    check(allocated && allocated == group[3] && group[1] == 3 && group[2] == 11);
    check(bytes(group.data(), static_cast<Word>(-8)) == 0 && group[3] == 0);
    std::printf("bytes grow capacity=11 eax=pointer clear=0\n");
    using Create = Word*(__stdcall*)(Word);
    using Release = Word(__thiscall*)(Word*, Word);
    const auto create = reinterpret_cast<Create>(GetProcAddress(
        reinterpret_cast<HMODULE>(const_cast<BYTE*>(image)), "CreateArealMap"));
    Word player = 0;
    Word* owner = create(ptr(&player));
    const auto replace = reinterpret_cast<Size>(const_cast<BYTE*>(image) + 0x2200);
    check(replace(owner + 4, 1) == 17);
    auto* rows = reinterpret_cast<Word*>(owner[7]);
    check(rows[-1] == 17);
    check(size(rows + 11, 1) == 17 && size(rows + 16, 1) == 17);
    check(bytes(owner + 9, 8) == owner[12]);
    const Word slot = *reinterpret_cast<const Word*>(owner[0] + 0x34);
    check(reinterpret_cast<Release>(slot)(owner, 1) == ptr(owner));
    std::printf("owner typed=17 bytes=24 release=1\n");
}

static void player_event_scenarios(const BYTE* image) {
    using Allocate = Word*(__cdecl*)(Word);
    using Construct = Word(__thiscall*)(Word*, Word);
    using Create = Word*(__stdcall*)(Word);
    using Count = Word(__stdcall*)(Word*);
    using Resize = Word(__thiscall*)(Word*, Word);
    using Event = Word(__fastcall*)(Word*, Word, Word);
    using Release = Word(__fastcall*)(Word*);
    const auto allocate = reinterpret_cast<Allocate>(image + 0x2e244);
    const auto construct = reinterpret_cast<Construct>(image + 0x1cfb0);
    const auto create = reinterpret_cast<Create>(image + 0x145c0);
    const auto* profile = reinterpret_cast<const Word*>(image + 0x42fcc);

    // This is the isolated second event. No scene or player service is called.
    Word* const system = allocate(0x2ac);
    check(system != nullptr);
    // The full loader ordinarily sets these descriptors before destruction.
    system[0x1c / 4] = 0;
    system[0x20 / 4] = 0;
    check(construct(system, 0) == ptr(system));
    check(system[0] == ptr(image + 0x39810));
    const auto* system_table = reinterpret_cast<const Word*>(system[0]);
    check(system_table[1] == ptr(image + 0x20d80));
    check(system_table[5] == ptr(image + 0x20300));
    const auto count = reinterpret_cast<Count>(system_table[5]);
    Word* const areas = system + 0x24 / 4;
    check(areas[0] == ptr(image + 0x39994));
    const auto* area_table = reinterpret_cast<const Word*>(areas[0]);
    check(area_table[2] == ptr(image + 0x27210));
    const auto resize = reinterpret_cast<Resize>(area_table[2]);

    Word* const owner = create(0);
    check(owner && owner[0] == ptr(image + 0x39130));
    const auto* table = reinterpret_cast<const Word*>(owner[0]);
    check(table[1] == ptr(image + 0x1340) && table[2] == ptr(image + 0x1370));
    const auto event = reinterpret_cast<Event>(table[2]);
    const Word* const typed = owner + 0x10 / 4;
    const Word* const bytes = owner + 0x24 / 4;
    check(typed[0] == ptr(image + 0x39198) && bytes[0] == ptr(image + 0x39180));
    const auto* typed_table = reinterpret_cast<const Word*>(typed[0]);
    const auto* bytes_table = reinterpret_cast<const Word*>(bytes[0]);
    check(typed_table[2] == ptr(image + 0x2200) && bytes_table[2] == ptr(image + 0x25e0));
    owner[3] = ptr(system);

    // Seven stock Land.map area counts, followed by a valid empty system.
    constexpr std::array<Word, 8> counts = {343, 378, 900, 1154, 4990, 1024, 652, 0};
    constexpr std::array<Word, 4> args = {1, 2, 0x80000000, 0xffffffff};
    std::array<Word, 21> expected_row{};
    expected_row[0] = ptr(image + 0x391ec);
    expected_row[11] = ptr(image + 0x3920c);
    expected_row[15] = 16;
    expected_row[16] = ptr(image + 0x391f4);
    expected_row[20] = 16;
    for (size_t n = 0; n < counts.size(); ++n) {
        const Word size = counts[n];
        const Word arg = args[n % args.size()];
        check(resize(areas, size) == size + 16 && count(system) == size);
        check(*profile == 0);
        std::array<BYTE, 0xa4> before;
        std::memcpy(before.data(), owner, before.size());
        const Word eax = event(owner, 4, arg);
        check(*profile == 0 && eax == 0 && count(system) == size);
        const auto* after = reinterpret_cast<const BYTE*>(owner);
        for (const auto span : {std::array<size_t, 2>{0, 0x14}, {0x20, 0x28}, {0x34, 0xa4}}) {
            check(std::memcmp(before.data() + span[0], after + span[0], span[1] - span[0]) == 0);
        }
        for (const auto* group : {typed, bytes}) {
            check(group[1] == size && group[2] == size + 16 && group[3] != 0 && group[4] == 16);
        }
        const auto* const rows = reinterpret_cast<const Word*>(typed[3]);
        check(rows[-1] == typed[2]);
        for (Word r = 0; r < typed[2]; ++r) {
            check(std::memcmp(rows + r * expected_row.size(), expected_row.data(),
                              sizeof(expected_row)) == 0);
        }
        std::printf("message4 %u %u %u %u %u %u %u %u\n", size, arg, eax,
                    typed[1], typed[2], bytes[1], bytes[2], rows[-1]);
    }
    check(reinterpret_cast<Release>(table[1])(owner) == 0);
    check(count(system) == counts.back());
    check(reinterpret_cast<Release>(system_table[1])(system) == 0);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 2;
    const bool inspect = std::wcscmp(argv[2], L"--factory") == 0;
    const bool arrays = std::wcscmp(argv[2], L"--array-scenarios") == 0;
    const bool copies = std::wcscmp(argv[2], L"--array-copy-stdio") == 0;
    const bool owners = std::wcscmp(argv[2], L"--owner-scenarios") == 0;
    const bool events = std::wcscmp(argv[2], L"--event-scenarios") == 0;
    const bool player_events = std::wcscmp(argv[2], L"--player-event-scenarios") == 0;
    if (!inspect && !arrays && !copies && !owners && !events && !player_events &&
        std::wcscmp(argv[2], L"--stdio") != 0) return 2;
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
    else if (owners) owner_scenarios(image);
    else if (events) event_scenarios(image);
    else if (player_events) player_event_scenarios(image);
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
