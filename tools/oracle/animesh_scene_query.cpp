// AniMesh.dll RVAs 0x12d0, 0x1320 and 0x6f70, with bounded synthetic objects.
// Build in an x86 Native Tools prompt with /std:c++20 /Od /EHsc /W4 /WX /MT.
// Pass the checked GOG AniMesh.dll and --stdio. Packets are little-endian.
#include "gog_image.h"
#include <bit>
#include <cstdint>
#include <cstdio>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);
using Request = std::array<Word, 10>;
constexpr size_t SceneWords = 0x800 / 4, MeshWords = 0x20 / 4;
using Reply = std::array<Word, 7 + SceneWords + MeshWords + 1>;
using Scene = std::array<Word, SceneWords>;
using Mesh = std::array<Word, MeshWords>;
using Query = Word (__fastcall*)(void*, Word, Word*);

constexpr Word SceneId = 0x2000, OuterId = 0x3000, MeshSubId = 0x1014, TableId = 0x4000;
struct Fixture {
    Scene scene{};
    Mesh mesh{};
    std::array<Word, 1> outer{};
    std::array<Word, 1> scene_table{}, outer_table{}, sub_table{};
    Word* output{};
    Word result{}, written{}, write_enabled{};
    Word calls{}, receiver{}, iid{}, before{}, same_output{};
};
static Fixture* active = nullptr;

static Word __fastcall delegated(void* self, Word iid, Word* output) {
    auto& f = *active;
    ++f.calls;
    f.receiver = self == f.scene.data() ? SceneId :
                 self == f.outer.data() ? OuterId :
                 self == f.mesh.data() + 5 ? MeshSubId : 0xffffffff;
    f.iid = iid;
    f.same_output = output == f.output;
    f.before = *output;
    if (f.write_enabled) *output = f.written;
    return f.result;
}

static bool run(BYTE* image, const Request& q, Reply& reply) {
    // Restrict native reads to the synthetic 0x800-byte scene allocation.
    if (q[0] > 3 || q[1] > 0x3ff || q[2] > 1 || q[3] > 1 || q[7] > 1) return false;
    Fixture f{};
    for (Word i = 0; i < SceneWords; ++i)
        f.scene[i] = std::rotl(q[9] + i * 0x9e3779b9u, int(i & 31));
    for (Word i = 0; i < MeshWords; ++i) f.mesh[i] = q[9] ^ (0x53120000u + i);
    f.scene_table[0] = q[0] == 2 ? reinterpret_cast<Word>(image + 0x1320) : reinterpret_cast<Word>(&delegated);
    f.outer_table[0] = reinterpret_cast<Word>(&delegated);
    f.sub_table[0] = reinterpret_cast<Word>(&delegated);
    f.outer[0] = reinterpret_cast<Word>(f.outer_table.data());
    f.scene[0] = reinterpret_cast<Word>(f.scene_table.data());
    f.scene[1] = q[2] ? reinterpret_cast<Word>(f.outer.data()) : 0;
    const Word offset = (q[0] == 3 ? 0x68 : 0x198) + 4 * (48 * (q[1] >> 8) + (q[1] & 255));
    if (offset / 4 >= SceneWords) return false;
    f.scene[offset / 4] = q[4];
    f.mesh[5] = reinterpret_cast<Word>(f.sub_table.data());
    f.mesh[6] = q[3] ? reinterpret_cast<Word>(f.scene.data()) : 0;
    Word output = q[8];
    f.output = &output;
    f.result = q[5]; f.written = q[6]; f.write_enabled = q[7];
    active = &f;
    const Word result = q[0] == 3
        ? reinterpret_cast<Query>(image + 0x12d0)(f.scene.data(), q[1], &output)
        : q[0] == 0
        ? reinterpret_cast<Query>(image + 0x1320)(f.scene.data(), q[1], &output)
        // 0x6f70 preserves incoming EDX for the virtual call. This signature
        // supplies that register and the same single stack argument.
        : reinterpret_cast<Query>(image + 0x6f70)(f.mesh.data(), q[1], &output);
    // Normalize only the four known object and vtable addresses.
    const Word outer = reinterpret_cast<Word>(f.outer.data());
    const Word scene = reinterpret_cast<Word>(f.scene.data());
    if (f.scene[0] != reinterpret_cast<Word>(f.scene_table.data()) ||
        (f.scene[1] != 0 && f.scene[1] != outer) ||
        f.mesh[5] != reinterpret_cast<Word>(f.sub_table.data()) ||
        (f.mesh[6] != 0 && f.mesh[6] != scene) ||
        f.outer[0] != reinterpret_cast<Word>(f.outer_table.data()) ||
        f.scene_table[0] != (q[0] == 2 ? reinterpret_cast<Word>(image + 0x1320) : reinterpret_cast<Word>(&delegated)) ||
        f.outer_table[0] != reinterpret_cast<Word>(&delegated) ||
        f.sub_table[0] != reinterpret_cast<Word>(&delegated)) return false;
    f.scene[0] = TableId; f.scene[1] = f.scene[1] ? OuterId : 0;
    f.mesh[5] = TableId; f.mesh[6] = f.mesh[6] ? SceneId : 0;
    f.outer[0] = TableId;
    reply[0] = result; reply[1] = output; reply[2] = f.calls;
    reply[3] = f.receiver; reply[4] = f.iid;
    reply[5] = f.before; reply[6] = f.same_output;
    size_t at = 7;
    for (Word v : f.scene) reply[at++] = v;
    for (Word v : f.mesh) reply[at++] = v;
    reply[at] = f.outer[0];
    active = nullptr;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio") ||
        _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const HMODULE module = map_gog_image(argv[1], 172032, {
        0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,
        0x61,0xb9,0x42,0x93,0x14,0x38,0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e});
    if (!module) return 3;
    for (;;) {
        Request q;
        const size_t n = std::fread(q.data(), 1, sizeof(q), stdin);
        if (!n && std::feof(stdin)) return std::fflush(stdout) ? 4 : 0;
        Reply reply{};
        if (n != sizeof(q) || !run(reinterpret_cast<BYTE*>(module), q, reply) ||
            std::fwrite(reply.data(), 1, sizeof(reply), stdout) != sizeof(reply)) return 5;
    }
}
