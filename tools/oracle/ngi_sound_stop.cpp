#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>

using Word = std::uint32_t;
using Row = std::array<Word,0x88 / 4>;
using Group = std::array<Word,0x20 / 4>;
using StopGroup = Word (__stdcall*)(Word*,Word);
constexpr Word fill = 0xa5a5a5a5;

struct Context {
    Group* group;
    std::array<Row,3>* alternate;
    Word* hresult;
    unsigned calls;
    bool rebind;
    std::array<Word,3> order;
    std::array<Word,3> prior_hresult;
};
struct Buffer { void** table; Context* context; Word tag; };

static void words(const Word* data, size_t count) {
    for (size_t i = 0; i < count; ++i) std::printf(" %08x", data[i]);
}

static Word __stdcall stop(Buffer* receiver) {
    Context& c = *receiver->context;
    c.prior_hresult[c.calls] = *c.hresult;
    c.order[c.calls++] = receiver->tag;
    if (c.rebind && receiver->tag == 0) {
        (*c.group)[0x0c / 4] = 1;
        (*c.group)[0x14 / 4] = reinterpret_cast<Word>(c.alternate->data());
    }
    return receiver->tag == 0 ? 0x80004005 : 1;
}

static bool run(const BYTE* image, Word handle, bool rebind) {
    const auto entry = reinterpret_cast<StopGroup>(image + 0xdef0);
    auto* hresult = reinterpret_cast<Word*>(const_cast<BYTE*>(image) + 0x3a464);
    const Word baseline = *hresult;
    Group group{};
    std::array<Row,3> rows{}, alternate{};
    std::array<void*,0x48 / 4 + 1> table{};
    table[0x48 / 4] = reinterpret_cast<void*>(stop);
    Context context{&group,&alternate,hresult,0,rebind,{},{}};
    Buffer first{table.data(),&context,0};
    Buffer last{table.data(),&context,2};
    for (auto& row : rows) row.fill(fill);
    rows[0][0] = reinterpret_cast<Word>(&first);
    rows[1][0] = 0;
    rows[2][0] = reinterpret_cast<Word>(&last);
    group[0x0c / 4] = static_cast<Word>(rows.size());
    group[0x14 / 4] = reinterpret_cast<Word>(rows.data());
    auto expected = rows;
    auto expected_group = group;
    if (rebind) {
        expected_group[0x0c / 4] = 1;
        expected_group[0x14 / 4] = reinterpret_cast<Word>(alternate.data());
    }
    for (Word index = 0; index < 3; index += 2) {
        if (handle != 0xffffffff && handle != index) continue;
        expected[index][0x6c / 4] = 0;
        reinterpret_cast<BYTE*>(expected[index].data())[0x81] = 0;
        reinterpret_cast<BYTE*>(expected[index].data())[0x82] = 0;
    }
    *hresult = 0x3a3b3c3d;
    const Word eax = entry(group.data(),handle);
    const Word hr = *hresult;
    *hresult = baseline;
    const bool order = handle == 0xffffffff ? context.calls == 2 && context.order[0] == 0 && context.order[1] == 2 :
        handle == 1 ? context.calls == 0 : context.calls == 1 && context.order[0] == handle;
    const Word expected_hr = handle == 1 ? 0x3a3b3c3d : handle == 0 ? 0x80004005 : 1;
    // Normalize the backing pointer and the two known COM buffer pointers.
    Group normalized = group;
    normalized[0x14 / 4] = group[0x14 / 4] == reinterpret_cast<Word>(rows.data()) ? 0x3d601000 :
        group[0x14 / 4] == reinterpret_cast<Word>(alternate.data()) ? 0x3d602000 : 0;
    auto normalized_rows = rows;
    for (auto& row : normalized_rows) {
        if (row[0] == reinterpret_cast<Word>(&first)) row[0] = 0x3d606100;
        else if (row[0] == reinterpret_cast<Word>(&last)) row[0] = 0x3d606120;
    }
    std::printf("S %08x %u %08x %08x %u", handle, rebind ? 1u : 0u, eax, hr, context.calls);
    words(normalized.data(), normalized.size());
    for (const auto& row : normalized_rows) words(row.data(), row.size());
    for (const auto& row : alternate) words(row.data(), row.size());
    words(context.order.data(), context.calls);
    words(context.prior_hresult.data(), context.calls);
    std::puts("");
    return order && rows == expected && group == expected_group && alternate == std::array<Row,3>{} &&
        hr == expected_hr && eax == (handle == 1 ? 0 : expected_hr);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || !load_gog_animesh_image(argv[1])) return 2;
    const auto* ngi = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!ngi || !run(ngi,0,false) || !run(ngi,1,false) || !run(ngi,2,false) || !run(ngi,0xffffffff,true)) return 3;
    const auto entry = reinterpret_cast<StopGroup>(ngi + 0xdef0);
    Group empty{};
    if (entry(empty.data(), 0xffffffff) != 0 || entry(empty.data(), 0x7fffffff) != 0x80000000 || empty != Group{}) return 3;
    empty[0x0c / 4] = 0xffffffff;
    const Group negative = empty;
    if (entry(empty.data(), 0xffffffff) != 0xffffffff || empty != negative) return 3;
    return 0;
}
