// Inspect the attachment slot installed by Control.dll 0x2d4b0 and run
// 0x2dc20 with the fallback factory followed by a real class-15 device.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>

using Word = uint32_t;
using Append = BYTE* (__thiscall*)(Word*, Word, Word, Word*);
using Run = void (__thiscall*)(Word*);

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const auto mesh = reinterpret_cast<BYTE*>(load_gog_animesh_image(argv[1]));
    const auto control = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Control.dll"));
    if (!mesh || !control) return 3;
    const auto append = reinterpret_cast<Append>(control + 0x2d4b0);
    const auto run = reinterpret_cast<Run>(control + 0x2dc20);
    std::setvbuf(stdout, nullptr, _IONBF, 0);
    constexpr std::array<Word, 30> attachment_slots = {
        0x27170, 0x296f0, 0x217e0, 0x238b0, 0x217e0, 0x217e0, 0x217e0, 0x217e0,
        0x254e0, 0x217e0, 0x217e0, 0x217e0, 0x217e0, 0x217e0, 0x22b00, 0x217e0,
        0x247a0, 0x217e0, 0x217e0, 0x217e0, 0x217e0, 0x217e0, 0x217e0, 0x217e0,
        0x217e0, 0x217e0, 0x217e0, 0x217e0, 0x217e0, 0x296f0,
    };
    auto append_tag = [&](std::array<Word, 0x670 / 4>& owner, Word tag,
                          std::array<Word, 128>& descriptor, Word** table) {
        descriptor[0] = tag;
        descriptor[1] = tag;
        descriptor[6] = UINT32_MAX;
        const Word index = owner[0x5c0 / 4];
        if (!append(owner.data(), 0, 0, descriptor.data())) return static_cast<Word*>(nullptr);
        if (owner[0x5c0 / 4] != index + 1 || !table[index]) return static_cast<Word*>(nullptr);
        return table[index];
    };
    auto read_rva = [&](Word* device, Word slot) {
        const auto vtable = reinterpret_cast<const Word*>(device[0]);
        return vtable[slot / 4] - reinterpret_cast<Word>(control);
    };

    for (Word tag = 1; tag <= 30; ++tag) {
        std::printf("tag %02x", tag);
        std::array<Word, 0x670 / 4> owner{};
        std::array<Word, 128> descriptor{};
        std::array<Word*, 8> table{};
        owner[0x5bc / 4] = reinterpret_cast<Word>(table.data());
        owner[0x5c4 / 4] = static_cast<Word>(table.size());
        Word* device = append_tag(owner, tag, descriptor, table.data());
        if (!device || read_rva(device, 4) != attachment_slots[tag - 1]) return 4;
        std::printf(" table=%05x slot4=%05x\n", device[0] - reinterpret_cast<Word>(control), read_rva(device, 4));
    }

    for (const Word tag : {0u, 31u, 34u, UINT32_MAX}) {
        std::array<Word, 0x670 / 4> owner{};
        std::array<Word, 128> descriptor{}, tag15_descriptor{};
        std::array<Word*, 8> table{};
        std::array<Word, 0x6dc / 4> scene{};
        std::array<Word, 12> scene_vtable{};
        scene[0] = reinterpret_cast<Word>(scene_vtable.data());
        scene[0x6d8 / 4] = 3;
        scene_vtable[0x2c / 4] = reinterpret_cast<Word>(mesh + 0x2fd0);
        owner[0x1c / 4] = reinterpret_cast<Word>(scene.data());
        owner[0x5bc / 4] = reinterpret_cast<Word>(table.data());
        owner[0x5c4 / 4] = static_cast<Word>(table.size());
        Word* other = append_tag(owner, tag, descriptor, table.data());
        Word* tag15 = append_tag(owner, 15, tag15_descriptor, table.data());
        if (!other || !tag15 || read_rva(other, 4) != 0x217e0 || read_rva(tag15, 4) != 0x22b00) return 5;
        tag15[0x3c / 4] = reinterpret_cast<Word>(owner.data());
        std::array<Word, 0xa4 / 4> before{};
        std::memcpy(before.data(), other, sizeof(before));
        const auto before_latch = reinterpret_cast<BYTE*>(tag15)[0x94];
        run(owner.data());
        const auto after_latch = reinterpret_cast<BYTE*>(tag15)[0x94];
        if (std::memcmp(before.data(), other, sizeof(before)) || before_latch != 0 || after_latch != 1) return 6;
        std::printf("fallback %08x table=%05x slot4=%05x next_latch=%u>%u row_preserved=1\n",
                    tag, other[0] - reinterpret_cast<Word>(control), read_rva(other, 4), before_latch, after_latch);
    }
    return 0;
}
