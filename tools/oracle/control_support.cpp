// Build x86 with MSVC /std:c++17 /Od /EHsc. Pass the GOG AniMesh.dll path.
// The real Control.dll wrapper calls controlled world and scene callbacks.
// Packets are described in control/support/tests.rs.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);
using Request = std::array<Word, 75>;
using Response = std::array<Word, 189>;
struct Image {
    Word control, status, tags, pointers[4];
    BYTE st[80];
};
static_assert(sizeof(Image) == 108);

static const Request* input;
static Response* output;
static Word* published;
static Word known, count;
static Word* request_address;
static Word* reply_address;

static void pack_stack(Word* destination, const Image& image) {
    destination[0] = (image.status & 0xffffu) | (image.tags << 16);
    std::memcpy(destination + 1, image.st, sizeof(image.st));
}
static Image snapshot() {
    alignas(16) Image image{};
    __asm {
        fnsave image
        frstor image
    }
    return image;
}
static Word* event(Word kind, Word arg0, Word arg1) {
    if (count >= 3) std::abort();
    Word* e = output->data() + 1 + (count++) * 54;
    e[0] = kind; e[1] = arg0; e[2] = arg1;
    std::memcpy(e + 24, published, 5 * sizeof(Word));
    pack_stack(e + 33, snapshot());
    return e;
}
static Word __fastcall world_query(void*, Word selector, const Word* point, Word zero,
                                  Word* request, Word* reply) {
    if ((selector != 6 && selector != 10) || zero != 0) std::abort();
    if (!request_address) { request_address = request; reply_address = reply; }
    if (request != request_address || reply != reply_address) std::abort();
    Word* e = event(1, selector, zero);
    std::memcpy(e + 3, point, 3 * sizeof(Word));
    std::memcpy(e + 6, request, 8 * sizeof(Word));
    e[14] = known;
    for (unsigned i = 0; i < 9; ++i)
        if (known & (1u << i)) e[15 + i] = reply[i];
    const unsigned base = selector == 6 ? 8 : 34;
    const Word reply_mask = (*input)[base + 1], request_mask = (*input)[base + 11];
    for (unsigned i = 0; i < 9; ++i) if (reply_mask & (1u << i)) reply[i] = (*input)[base + 2 + i];
    known |= reply_mask;
    for (unsigned i = 0; i < 8; ++i) if (request_mask & (1u << i)) request[i] = (*input)[base + 12 + i];
    return (*input)[base];
}
static Word __stdcall scene_extent(void*, Word mode, Word* extent) {
    if (mode != 2) std::abort();
    Word* e = event(2, mode, 0);
    std::memcpy(e + 29, extent, 4 * sizeof(Word));
    for (unsigned i = 0; i < 4; ++i) if ((*input)[29] & (1u << i)) extent[i] = (*input)[30 + i];
    return (*input)[28];
}

static bool run(const BYTE* control, const Request& q, Response& out) {
    if ((q[9] | q[35]) & ~0x1ffu || (q[19] | q[45]) & ~0xffu || q[29] & ~0xfu) return false;
    std::array<Word, 0x48 / 4> owner{};
    std::array<Word, 1> world{}, scene{};
    std::array<Word, 11> world_table{};
    std::array<Word, 10> scene_table{};
    world_table[0x28 / 4] = reinterpret_cast<Word>(&world_query);
    scene_table[0x24 / 4] = reinterpret_cast<Word>(&scene_extent);
    world[0] = reinterpret_cast<Word>(world_table.data());
    scene[0] = reinterpret_cast<Word>(scene_table.data());
    owner[0x44 / 4] = reinterpret_cast<Word>(world.data());
    owner[0x24 / 4] = reinterpret_cast<Word>(scene.data());
    const auto before_owner = owner;
    std::array<Word, 5> point_guard{0x12345678, q[0], q[1], q[2], 0x87654321};
    std::array<Word, 7> out_guard{0x11223344, q[3], q[4], q[5], q[6], q[7], 0x55667788};
    const auto before_point = point_guard;
    input = &q; output = &out; published = out_guard.data() + 1;
    known = 0x1f; count = 0; request_address = nullptr; reply_address = nullptr;
    alignas(16) Image initial{}, final_image{};
    initial.control = 0x007f; initial.status = q[54] & 0xffffu; initial.tags = q[54] >> 16;
    std::memcpy(initial.st, q.data() + 55, sizeof(initial.st));
    alignas(16) BYTE saved[512];
    Word* const self = owner.data();
    const Word* const point = point_guard.data() + 1;
    Word* const result = out_guard.data() + 1;
    const BYTE* const entry = control + 0x195a0;
    __asm {
        fxsave saved
        frstor initial
        push result
        push point
        mov ecx, self
        mov eax, entry
        call eax
        fnsave final_image
        fxrstor saved
    }
    if ((final_image.control & 0xffffu) != 0x007f || owner != before_owner ||
        point_guard != before_point || out_guard.front() != 0x11223344 ||
        out_guard.back() != 0x55667788) return false;
    out[0] = count;
    std::memcpy(out.data() + 163, published, 5 * sizeof(Word));
    pack_stack(out.data() + 168, final_image);
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    if (!load_gog_animesh_image(argv[1])) return 3;
    const auto control = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Control.dll"));
    if (!control) return 4;
    for (;;) {
        Request request;
        const size_t read = std::fread(request.data(), 1, sizeof(request), stdin);
        if (!read && std::feof(stdin)) break;
        if (read != sizeof(request)) return 5;
        Response result{};
        if (!run(control, request, result) ||
            std::fwrite(result.data(), 1, sizeof(result), stdout) != sizeof(result)) return 6;
    }
    return std::fflush(stdout) == 0 ? 0 : 7;
}
