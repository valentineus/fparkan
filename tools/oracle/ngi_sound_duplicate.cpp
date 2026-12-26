#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>

using Word = std::uint32_t;
using Row = std::array<Word, 0x88 / 4>;
using Group = std::array<Word, 0x20 / 4>;
using TryDuplicate = Word (__thiscall*)(Word*, Word*);
constexpr Word fill = 0xa5a5a5a5;
constexpr Word asset_pointer = 0x0aaa8888;
constexpr Word duplicated_buffer = 0x0ddd8888;
constexpr Word diagnostic_buffer = 0x0ddd9999;

struct Device {
    void** table;
    Group* group;
    std::array<Row, 3>* rows;
    std::array<Row, 3>* relocated;
    Row* target;
    Word* hresult;
    Word calls;
    bool change_count;
    bool change_base;
    std::array<Word,3> buffers;
    std::array<Word,3> prior_hresult;
};

static Word __stdcall duplicate(Device* device, Word buffer, Word* out) {
    const Word call = device->calls++;
    if (call >= device->buffers.size() || out != device->target->data()) std::abort();
    device->buffers[call] = buffer;
    device->prior_hresult[call] = *device->hresult;
    if (call == 0) {
        if (device->change_count) (*device->group)[0x0c / 4] = 3;
        if (device->change_base) (*device->group)[0x14 / 4] = reinterpret_cast<Word>(device->relocated->data());
        reinterpret_cast<BYTE*>(out)[0x7f] = 0xff;
        if (!device->change_count) *out = diagnostic_buffer;
        return 0x80004005;
    }
    (*device->rows)[1][0x60 / 4] = 0xab12;
    (*device->rows)[1][0x64 / 4] = 0xab34;
    (*device->rows)[1][0x68 / 4] = 0xab56;
    *out = duplicated_buffer;
    return 1;
}

static void words(const Word* data, size_t count) {
    for (size_t i = 0; i < count; ++i) std::printf(" %08x", data[i]);
}

static bool run(const BYTE* image, unsigned mode) {
    const auto entry = reinterpret_cast<TryDuplicate>(image + 0xe900);
    auto* hresult = reinterpret_cast<Word*>(const_cast<BYTE*>(image) + 0x3a464);
    const Word baseline = *hresult;
    Group group{};
    std::array<Row,3> rows{};
    std::array<Row,3> relocated{};
    for (auto& row : relocated) row.fill(0xc3c3c3c3);
    const auto before_relocated = relocated;
    for (unsigned i=0;i<rows.size();++i) {
        rows[i][0] = 0x01020304 + i;
        rows[i][0x78 / 4] = asset_pointer;
    }
    if (mode == 1) {
        rows[0][0] = 0;
        reinterpret_cast<BYTE*>(rows[1].data())[0x7f] = 1;
        rows[2][0x78 / 4] ^= 4;
    }
    const auto before_rows = rows;
    Row target;
    target.fill(fill);
    target[0x78 / 4] = asset_pointer;
    const auto before_target = target;
    std::array<void*, 6> table{};
    table[0x14 / 4] = reinterpret_cast<void*>(duplicate);
    const bool two_calls = mode == 2 || mode == 4;
    Device device{table.data(),&group,&rows,&relocated,&target,hresult,0,two_calls,mode == 4,{},{}};
    group[0x0c / 4] = mode == 0 ? 0xffffffff : mode == 1 ? 3 : 1;
    group[0x14 / 4] = mode == 0 ? 0 : reinterpret_cast<Word>(rows.data());
    group[0x18 / 4] = reinterpret_cast<Word>(&device);
    const auto before_group = group;
    *hresult = 0x3a3b3c3d;
    const BYTE result = static_cast<BYTE>(entry(group.data(), target.data()));
    const Word hr = *hresult;
    *hresult = baseline;
    auto expected = before_target;
    auto expected_group = before_group;
    auto expected_rows = before_rows;
    if (mode >= 2) reinterpret_cast<BYTE*>(expected.data())[0x7f] = 0;
    if (mode == 3) expected[0] = diagnostic_buffer;
    if (two_calls) {
        expected_group[0x0c / 4] = 3;
        if (mode == 4) expected_group[0x14 / 4] = reinterpret_cast<Word>(relocated.data());
        expected[0] = duplicated_buffer;
        reinterpret_cast<BYTE*>(expected.data())[0x7f] = 1;
        expected_rows[1][0x60 / 4] = expected[0x60 / 4] = 0xab12;
        expected_rows[1][0x64 / 4] = expected[0x64 / 4] = 0xab34;
        expected_rows[1][0x68 / 4] = expected[0x68 / 4] = 0xab56;
    }
    // Normalize only the group pointers to the fixture's named objects.
    Group normalized = group;
    normalized[0x14 / 4] = group[0x14 / 4] == reinterpret_cast<Word>(rows.data()) ? 0x3d601000 :
        group[0x14 / 4] == reinterpret_cast<Word>(relocated.data()) ? 0x3d602000 : 0;
    normalized[0x18 / 4] = group[0x18 / 4] == reinterpret_cast<Word>(&device) ? 0x3d604000 : 0;
    std::printf("D %u %u %08x %u", mode, result, hr, device.calls);
    words(normalized.data(), normalized.size());
    words(target.data(), target.size());
    for (const auto& row : rows) words(row.data(), row.size());
    for (const auto& row : relocated) words(row.data(), row.size());
    words(device.buffers.data(), device.calls);
    words(device.prior_hresult.data(), device.calls);
    std::puts("");
    return target == expected && rows == expected_rows && relocated == before_relocated && group == expected_group &&
        result == (two_calls ? 1u : 0u) && device.calls == (mode < 2 ? 0u : two_calls ? 2u : 1u) &&
        hr == (mode < 2 ? 0x3a3b3c3d : two_calls ? 1u : 0x80004005u) &&
        (mode < 2 || device.buffers[0] == rows[0][0]) && (!two_calls || device.buffers[1] == rows[1][0]);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || !load_gog_animesh_image(argv[1])) return 2;
    const auto* ngi = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!ngi) return 3;
    for (unsigned mode = 0; mode != 5; ++mode) if (!run(ngi,mode)) return 4;
    return 0;
}
