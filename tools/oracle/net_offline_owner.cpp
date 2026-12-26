// Net.dll 0x48f0 and 0x78c0. Load normally so CRT initialization runs.
// No networking is configured. Create and release only fresh offline owners.
#include "gog_image.h"
#include <array>
#include <bit>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>
#include <vector>

using Word = std::uint32_t;
using Get = Word*(WINAPI*)(Word);
using Create = Word*(WINAPI*)(Word, Word);
using Count = Word(WINAPI*)();
using Release = Word(__thiscall*)(Word*);
struct Request { Word phase, index; };
struct Reply { Word eax, count, first, last; };
static_assert(sizeof(void*) == 4 && sizeof(Request) == 8 && sizeof(Reply) == 16);
static constexpr Word HeadAddress = 0x20000, NodeAddress = 0x30000, OwnerAddress = 0x40000;

static void check_impl(bool ok, int line) {
    if (!ok) {
        std::fprintf(stderr, "Net offline fixture check failed at line %d\n", line);
        std::abort();
    }
}
#define check(ok) check_impl((ok), __LINE__)

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word* address(Word p) { return reinterpret_cast<Word*>(p); }

struct Module {
    Word image;
    Get get;
    Create create;
    Count count;
    Word* head;
    Word observed;
};
using Owners = std::array<Word*, 3>;

static Word global(const Module& module, Word rva) { return *address(module.image + rva); }

static void release_owner(const Module& module, Owners& owners, Word index) {
    Word* owner = owners[index];
    check(owner && owner[1] == index && owner[0] == module.image + 0xe6d8);
    const Word entry = address(owner[0])[1];
    check(entry == module.image + 0x4d90);
    check(std::bit_cast<Release>(entry)(owner) == 0);
    owners[index] = nullptr;
}

// Validate both directions and every owner identity before normalizing pointers.
// The sentinel has only two initialized link words.
struct Ring {
    Word first, last, count;
    std::array<Word, 3> nodes;
};
static Ring ring(const Module& module, const Owners& owners) {
    check(global(module, 0x2100c) == ptr(module.head));
    const Word head = ptr(module.head);
    Ring result{};
    Word node = module.head[0], previous = head;
    for (Word index = 0; index < owners.size(); ++index) {
        if (!owners[index]) continue;
        check(node != head);
        const Word* words = address(node);
        check(words[1] == previous && words[2] == ptr(owners[index]));
        check(owners[index][1] == index);
        result.nodes[index] = node;
        previous = node;
        node = words[0];
        ++result.count;
    }
    check(node == head && module.head[1] == previous);
    check(global(module, 0x21010) == result.count && module.count() == result.count);
    result.first = module.head[0];
    result.last = module.head[1];
    return result;
}

static Word normalize_node(const Module& module, const Ring& state, Word value) {
    if (value == ptr(module.head)) return HeadAddress;
    for (Word i = 0; i < state.nodes.size(); ++i)
        if (state.nodes[i] && value == state.nodes[i]) return NodeAddress + i * 0x100;
    check(false);
    return 0;
}

static Reply run(const Module& module, const Request& request) {
    check(request.phase < 8 && request.index < 4);
    Owners owners{};
    check(ring(module, owners).count == 0);
    const Word count = request.phase == 0 ? 0 : request.phase == 1 ? 1 : 3;
    for (Word i = 0; i < count; ++i) {
        owners[i] = module.create(0, i);
        check(owners[i] && owners[i][1] == i && owners[i][0] == module.image + 0xe6d8);
    }
    if (request.phase == 3 || request.phase == 4 || request.phase == 5) release_owner(module, owners, 1);
    if (request.phase == 4 || request.phase == 5 || request.phase == 7) release_owner(module, owners, 2);
    if (request.phase == 5 || request.phase == 6) release_owner(module, owners, 0);
    const Ring before = ring(module, owners);
    const Word head_first = module.head[0], head_last = module.head[1];
    std::array<std::array<Word, 3>, 3> nodes{};
    std::array<std::vector<BYTE>, 3> objects;
    for (Word i = 0; i < owners.size(); ++i) {
        if (!owners[i]) continue;
        std::memcpy(nodes[i].data(), address(before.nodes[i]), 12);
        const auto* bytes = reinterpret_cast<const BYTE*>(owners[i]);
        objects[i].assign(bytes, bytes + 0x3a44);
    }
    const Word* found = module.get(request.index);
    check(found == (request.index < owners.size() ? owners[request.index] : nullptr));
    const Ring after = ring(module, owners);
    check(before.count == after.count && before.nodes == after.nodes);
    check(module.head[0] == head_first && module.head[1] == head_last);
    check(*reinterpret_cast<const BYTE*>(module.image + 0x21008) == module.observed);
    for (Word i = 0; i < owners.size(); ++i) {
        if (!owners[i]) continue;
        check(std::memcmp(nodes[i].data(), address(after.nodes[i]), 12) == 0);
        check(std::memcmp(objects[i].data(), owners[i], 0x3a44) == 0);
    }
    Reply reply{found ? OwnerAddress + request.index * 0x100 : 0, after.count,
        normalize_node(module, after, after.first), normalize_node(module, after, after.last)};
    for (Word i = 0; i < owners.size(); ++i)
        if (owners[i]) release_owner(module, owners, i);
    check(ring(module, owners).count == 0);
    return reply;
}

struct OwnerReply { std::array<Word, 17> words; };
static_assert(sizeof(OwnerReply) == 68);
static constexpr Word NestedAddress = 0x60000;
using Setup = Word(__thiscall*)(Word*, Word, Word, Word, Word);

static Word call_setup(Setup setup, Word* owner, Word incoming_eax, const Word* words) {
    Word outgoing_eax;
    __asm {
        mov edx, words
        push dword ptr [edx + 0xc]
        push dword ptr [edx + 0x8]
        push dword ptr [edx + 0x4]
        push dword ptr [edx]
        mov ecx, owner
        mov eax, incoming_eax
        call setup
        mov outgoing_eax, eax
    }
    return outgoing_eax;
}

static void check_constructed(const Module& module, const Word* owner, Word index, Word parameter) {
    const auto* bytes = reinterpret_cast<const BYTE*>(owner);
    check(owner[0] == module.image + 0xe6d8 && owner[1] == index && owner[2] == parameter);
    check(bytes[0xc] == 0 && bytes[0x20] == 0 && bytes[0x21] == 0 && bytes[0x22] == 1);
    for (Word at : {0x10u, 0x14u, 0x18u, 0x1cu}) check(owner[at / 4] == 0);
    const auto* nested = address(owner[0x384c / 4]);
    check(nested && nested[0] == ptr(nested) && nested[1] == ptr(nested));
    check(bytes[0x3848] == static_cast<BYTE>(parameter));
    for (Word row = 0; row < 10; ++row) {
        const Word start = 0x28 + row * 0x59c;
        for (Word offset : {start - 4, start, start + 4, start + 8, start + 0xc,
                            start + 0x10, start + 0x590, start + 0x594})
            check(owner[offset / 4] == 0);
    }
    check(owner[0x3840 / 4] == UINT32_MAX && owner[0x3858 / 4] == UINT32_MAX);
    check(bytes[0x3844] == 0 && owner[0x383c / 4] == 0 && owner[0x3850 / 4] == 0);
    check(owner[0x39e8 / 4] == 0 && owner[0x39ec / 4] == 0 && owner[0x39f0 / 4] == 60000);
    check(owner[0x3854 / 4] == 0 && owner[0x385c / 4] == 8 && bytes[0x3860] == 0);
    check(bytes[0x3960] == 0 && owner[0x3964 / 4] == 0 && bytes[0x3968] == 0 && bytes[0x39a8] == 0);
}

struct OwnerSnapshot {
    std::array<std::vector<BYTE>, 3> owner;
    std::array<std::vector<BYTE>, 3> nested;
};
static OwnerSnapshot capture_owners(const Owners& owners) {
    OwnerSnapshot result;
    for (Word i = 0; i < owners.size(); ++i) {
        if (!owners[i]) continue;
        const auto* bytes = reinterpret_cast<const BYTE*>(owners[i]);
        result.owner[i].assign(bytes, bytes + 0x3a44);
        const auto* nested = reinterpret_cast<const BYTE*>(address(owners[i][0x384c / 4]));
        result.nested[i].assign(nested, nested + 0x118);
    }
    return result;
}
static void check_owners(const Owners& owners, const OwnerSnapshot& snapshot) {
    for (Word i = 0; i < owners.size(); ++i) {
        if (!owners[i]) continue;
        check(std::memcmp(owners[i], snapshot.owner[i].data(), 0x3a44) == 0);
        check(std::memcmp(address(owners[i][0x384c / 4]), snapshot.nested[i].data(), 0x118) == 0);
    }
}

static OwnerReply run_owner(const Module& module, Word phase, Word index) {
    check(phase < 4 && index < 3);
    for (Word rva : {0xe7f8u, 0xe7fcu, 0xe800u, 0xe804u}) check(global(module, rva) == 0);
    Owners owners{};
    check(ring(module, owners).count == 0);
    for (Word i = 0; i < phase; ++i) {
        owners[i] = module.create(0, i);
        check(owners[i] != nullptr);
        check_constructed(module, owners[i], i, 0);
    }
    const bool existed = owners[index] != nullptr;
    const OwnerSnapshot before_create = capture_owners(owners);
    const Ring before = ring(module, owners);
    Word* created = module.create(0, index);
    check((created == nullptr) == existed);
    check_owners(owners, before_create);
    if (created) {
        owners[index] = created;
        check_constructed(module, created, index, 0);
    } else {
        const Ring after = ring(module, owners);
        check(before.count == after.count && before.nodes == after.nodes &&
              before.first == after.first && before.last == after.last);
    }
    OwnerReply reply{};
    if (created) {
        const Word table = created[0];
        const Word setup_entry = address(table)[2], mode_entry = address(table)[0x30 / 4];
        check(setup_entry == module.image + 0x4ad0 && mode_entry == module.image + 0x4ac0);
        const Word first_words[] = {0, 0, 0, 0};
        const Word next_words[] = {0x88776655, 0x44332211, 0xcafef00d, 0x01020304};
        const Word first = call_setup(std::bit_cast<Setup>(setup_entry), created, 0x12345678, first_words);
        check(first == ptr(created) + 0x10);
        const OwnerSnapshot configured = capture_owners(owners);
        const Word repeated = call_setup(std::bit_cast<Setup>(setup_entry), created, 0xa5a55a5a, next_words);
        check(repeated == 0xa5a55a01);
        check_owners(owners, configured);
        const Word mode = std::bit_cast<Release>(mode_entry)(created);
        check(mode == UINT32_MAX && reinterpret_cast<const BYTE*>(created)[0xc] == 1);
        for (Word at : {0x10u, 0x14u, 0x18u, 0x1cu}) check(created[at / 4] == 0);
        reply.words[0] = OwnerAddress + index * 0x100;
        reply.words[5] = 0x1000e6d8;
        reply.words[6] = created[1];
        reply.words[7] = created[2];
        reply.words[8] = NestedAddress + index * 0x100;
        reply.words[9] = OwnerAddress + index * 0x100 + 0x10;
        reply.words[10] = repeated;
        reply.words[11] = mode;
        reply.words[12] = reinterpret_cast<const BYTE*>(created)[0xc];
        for (Word i = 0; i < 4; ++i) reply.words[13 + i] = created[0x10 / 4 + i];
    }
    const OwnerSnapshot before_duplicate = capture_owners(owners);
    const Ring before_dup = ring(module, owners);
    check(module.create(1, index) == nullptr);
    check_owners(owners, before_duplicate);
    const Ring after = ring(module, owners);
    check(before_dup.count == after.count && before_dup.nodes == after.nodes &&
          before_dup.first == after.first && before_dup.last == after.last);
    reply.words[2] = after.count;
    reply.words[3] = normalize_node(module, after, after.first);
    reply.words[4] = normalize_node(module, after, after.last);
    for (Word i = 0; i < owners.size(); ++i)
        if (owners[i]) release_owner(module, owners, i);
    check(ring(module, owners).count == 0);
    return reply;
}

static Word configure_owner(const Module& module, Word* owner) {
    const Word table = owner[0];
    const Word setup = address(table)[0x08 / 4], mode = address(table)[0x30 / 4];
    check(setup == module.image + 0x4ad0 && mode == module.image + 0x4ac0);
    const Word words[4]{};
    check(call_setup(std::bit_cast<Setup>(setup), owner, 0, words) == ptr(owner) + 0x10);
    const Word result = std::bit_cast<Release>(mode)(owner);
    check(result == UINT32_MAX);
    return result;
}

struct CleanupReply { std::array<Word, 16> words; };
static_assert(sizeof(CleanupReply) == 64);

static CleanupReply cleanup_cycle(const Module& module, Word phase, Word index, bool first_cycle) {
    CleanupReply reply{};
    Owners owners{};
    check(ring(module, owners).count == 0);
    Word mode = 0;
    for (Word i = 0; i < phase; ++i) {
        owners[i] = module.create(0, i);
        check(owners[i] != nullptr);
        check_constructed(module, owners[i], i, 0);
        mode = configure_owner(module, owners[i]);
    }
    const OwnerSnapshot before = capture_owners(owners);
    if (index < phase) {
        release_owner(module, owners, index);
        check_owners(owners, before);
        if (first_cycle) reply.words[0] = 1;
    }
    const Ring selected = ring(module, owners);
    if (first_cycle) {
        reply.words[2] = selected.count;
        reply.words[3] = normalize_node(module, selected, selected.first);
        reply.words[4] = normalize_node(module, selected, selected.last);
        for (Word i = 0; i < owners.size(); ++i)
            if (owners[i]) reply.words[5] |= 1u << i;
        reply.words[6] = mode;
    }
    for (Word i = 0; i < owners.size(); ++i)
        if (owners[i]) release_owner(module, owners, i);
    const Ring empty = ring(module, owners);
    check(empty.count == 0);
    if (first_cycle) {
        reply.words[7] = empty.count;
        reply.words[8] = normalize_node(module, empty, empty.first);
        reply.words[9] = normalize_node(module, empty, empty.last);
        owners[index] = module.create(0, index);
        check(owners[index] != nullptr);
        check_constructed(module, owners[index], index, 0);
        reply.words[10] = configure_owner(module, owners[index]);
        release_owner(module, owners, index);
        const Ring reused = ring(module, owners);
        reply.words[12] = reused.count;
        reply.words[13] = normalize_node(module, reused, reused.first);
        reply.words[14] = normalize_node(module, reused, reused.last);
    }
    return reply;
}

static Module module_from_handle(HMODULE dll) {
    check(dll != nullptr);
    Module module{};
    module.image = ptr(dll);
    module.get = std::bit_cast<Get>(GetProcAddress(dll, "GetNetworkInterface"));
    module.create = std::bit_cast<Create>(GetProcAddress(dll, "CreateNetworkInstance"));
    module.count = std::bit_cast<Count>(GetProcAddress(dll, "GetNetworkInstancesQty"));
    check(std::bit_cast<Word>(module.get) == module.image + 0x78c0);
    check(std::bit_cast<Word>(module.create) == module.image + 0x7820);
    check(std::bit_cast<Word>(module.count) == module.image + 0x78f0);
    module.head = address(global(module, 0x2100c));
    module.observed = *reinterpret_cast<const BYTE*>(module.image + 0x21008);
    const Owners empty{};
    check(module.head && module.head[0] == ptr(module.head) && module.head[1] == ptr(module.head));
    check(ring(module, empty).count == 0);
    return module;
}

static CleanupReply run_cleanup(const wchar_t* path, Word phase, Word index) {
    CleanupReply result{};
    for (Word cycle = 0; cycle < 2; ++cycle) {
        check(GetModuleHandleW(L"Net.dll") == nullptr);
        const HMODULE dll = LoadLibraryExW(path, nullptr,
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
        const Module module = module_from_handle(dll);
        const CleanupReply reply = cleanup_cycle(module, phase, index, cycle == 0);
        if (cycle == 0) result = reply;
        check(FreeLibrary(dll) != 0);
        check(GetModuleHandleW(L"Net.dll") == nullptr);
    }
    result.words[15] = 1;
    return result;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || (std::wcscmp(argv[2], L"--stdio") && std::wcscmp(argv[2], L"--probe") &&
        std::wcscmp(argv[2], L"--owner-stdio") && std::wcscmp(argv[2], L"--cleanup-stdio"))) return 1;
    const std::array<BYTE, 32> sha = {
        0x91, 0x93, 0xe9, 0x43, 0x60, 0x64, 0xb0, 0xb3, 0x04, 0x4f, 0x7e, 0x5f, 0x22, 0xb9, 0x85, 0xe1,
        0x96, 0xe5, 0xec, 0x96, 0xd0, 0xfa, 0x87, 0x3e, 0x82, 0xd5, 0x6b, 0x35, 0xec, 0x32, 0xfa, 0xad};
    std::vector<wchar_t> absolute;
    const HANDLE file = open_gog_image(argv[1], 94208, sha, absolute);
    if (!file) return 2;
    if (!std::wcscmp(argv[2], L"--cleanup-stdio")) {
        if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 4;
        int result = 0;
        while (true) {
            Request request;
            const size_t n = std::fread(&request, 1, sizeof(request), stdin);
            if (!n && std::feof(stdin)) break;
            if (n != sizeof(request) || request.phase >= 4 || request.index >= 3) { result = 5; break; }
            const CleanupReply reply = run_cleanup(absolute.data(), request.phase, request.index);
            if (std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) { result = 6; break; }
        }
        if (std::fflush(stdout)) result = 7;
        CloseHandle(file);
        return result;
    }
    const HMODULE dll = LoadLibraryExW(absolute.data(), nullptr,
        LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    CloseHandle(file);
    if (!dll) return 3;
    const Module module = module_from_handle(dll);
    int result = 0;
    if (!std::wcscmp(argv[2], L"--owner-stdio")) {
        if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 4;
        while (true) {
            Request request;
            const size_t n = std::fread(&request, 1, sizeof(request), stdin);
            if (!n && std::feof(stdin)) break;
            if (n != sizeof(request) || request.phase >= 4 || request.index >= 3) { result = 5; break; }
            const OwnerReply reply = run_owner(module, request.phase, request.index);
            if (std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) { result = 6; break; }
        }
        if (std::fflush(stdout)) result = 7;
    } else if (!std::wcscmp(argv[2], L"--probe")) {
        std::printf("CRT observed byte=%02x, initial count=0, sentinel links verified\n", module.observed);
        for (Word phase = 0; phase < 8; ++phase) {
            for (Word index = 0; index < 4; ++index) {
                const Reply reply = run(module, {phase, index});
                std::printf("phase=%u index=%u eax=%08x count=%u first=%08x last=%08x\n",
                    phase, index, reply.eax, reply.count, reply.first, reply.last);
            }
        }
    } else {
        if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 4;
        while (true) {
            Request request;
            const size_t n = std::fread(&request, 1, sizeof(request), stdin);
            if (!n && std::feof(stdin)) break;
            if (n != sizeof(request) || request.phase >= 8 || request.index >= 4) { result = 5; break; }
            const Reply reply = run(module, request);
            if (std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) { result = 6; break; }
        }
        if (std::fflush(stdout)) result = 7;
    }
    return FreeLibrary(dll) && result == 0 ? 0 : result == 0 ? 8 : result;
}
