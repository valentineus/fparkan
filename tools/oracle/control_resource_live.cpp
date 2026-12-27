// Control.dll +0x21860/+0x21890 through the base device's actual vtable.
// The final case runs the same device through +0x2d340.
#include "gog_camera.h"
#include <cstdint>
#include <cstdio>
#include <cstring>

namespace {
using Word = std::uint32_t;
struct Node {
    Word* table;
    Word answer;
    Word queries;
    bool write_answer;
    bool bad_call;
};

Word __fastcall query(Node* node, Word key, Word selector, Word* value) {
    ++node->queries;
    if (key != 0x6000 || selector != 1) {
        node->bad_call = true;
        return 0;
    }
    if (node->write_answer) *value = node->answer;
    return 0;
}

struct Owner {
    Word words[0x700 / 4];
};

Word __fastcall category(BYTE* receiver, Word index);
static BYTE* owner_address;
static Word category_calls;
static bool bad_category;
Word __fastcall category(BYTE* receiver, Word index) {
    ++category_calls;
    if (receiver != owner_address + 0xc || index != 0) bad_category = true;
    return 0;
}

void dump(const char* name, const BYTE* bytes, unsigned size) {
    std::printf("%s=", name);
    for (unsigned i = 0; i < size; ++i) std::printf("%02x", bytes[i]);
    std::printf(" ");
}

// Initialize empty physical registers as well as the live caller register.
void start_stack() {
    const unsigned short cw = 0x007f;
    const Word caller = 0xc0000000;
    __asm {
        fninit
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fninit
        fldcw word ptr [cw]
        fld dword ptr [caller]
    }
}
} // namespace

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const HMODULE module = load_gog_camera_image(argv[1], GogCameraImage::control);
    if (!module) return 3;
    const Word image = reinterpret_cast<Word>(module);
    const Word* table = reinterpret_cast<const Word*>(image + 0x3c448);
    if (table[0x08 / 4] != image + 0x21820 ||
        table[0x14 / 4] != image + 0x21860 ||
        table[0x18 / 4] != image + 0x21890) return 4;
    const void* rate = reinterpret_cast<void*>(table[0x14 / 4]);
    const void* update = reinterpret_cast<void*>(table[0x18 / 4]);
    const void* budget = reinterpret_cast<void*>(image + 0x2d340);

    Word node_table[4] = {0, 0, 0, reinterpret_cast<Word>(&query)};
    Node node{node_table, 0, 0, true, false};
    Word descriptor[9] = {};
    Word device[0x54 / 4] = {};
    device[0] = reinterpret_cast<Word>(table);
    device[1] = 0x6000;
    device[0x44 / 4] = reinterpret_cast<Word>(&node);
    device[0x48 / 4] = reinterpret_cast<Word>(descriptor);
    const Word interval = 1;
    const Word allocation = 0x7f812345;
    const Word answers[] = {0x3f800000, 0, 0x7fc01234, 0x3f800000, 0};
    for (unsigned i = 0; i < 5; ++i) {
        node.answer = answers[i];
        node.queries = 0;
        node.write_answer = i != 4;
        device[0x50 / 4] = i == 3 ? 0 : 1;
        descriptor[8] = 0xbf000000;
        device[0x4c / 4] = 0xdeadbeef;
        BYTE fp[108] = {}, lower[10] = {};
        BYTE after[108] = {};
        Word rounded = 0xffffffff;
        start_stack();
        __asm {
            push interval
            lea ecx, device
            call rate
            lea eax, fp
            fnsave [eax]
            frstor [eax]
            fstp dword ptr [rounded]
            fld st(0)
            fstp tbyte ptr [lower]
            push allocation
            push interval
            lea ecx, device
            call update
            lea eax, after
            fnsave [eax]
        }
        if (node.bad_call) return 5;
        std::printf("case=%u sw=%02x%02x queries=%u multiplier=%08x ",
                    i, fp[5], fp[4], node.queries, device[0x4c / 4]);
        dump("st0", fp + 28, 10);
        dump("st1", fp + 38, 10);
        dump("lower", lower, 10);
        std::printf("rounded=%08x update_sw=%02x%02x ", rounded, after[5], after[4]);
        dump("update_st0", after + 28, 10);
        std::printf("\n");
    }

    // The test owner and node use the original device table and budget code.
    node.answer = 0x3f800000;
    node.queries = 0;
    node.write_answer = true;
    device[0x50 / 4] = 1;
    device[0x4c / 4] = 0xdeadbeef;
    descriptor[8] = 0x3f000000;
    Word owner_table[0x28 / 4] = {};
    owner_table[0x24 / 4] = reinterpret_cast<Word>(&category);
    Owner owner{};
    owner_address = reinterpret_cast<BYTE*>(&owner);
    owner.words[0xc / 4] = reinterpret_cast<Word>(owner_table);
    Word* devices[] = {device};
    owner.words[0x5bc / 4] = reinterpret_cast<Word>(devices);
    owner.words[0x5c0 / 4] = 1;
    Word* scratch = reinterpret_cast<Word*>(image + 0x486cc);
    for (unsigned i = 0; i < 6; ++i) scratch[i] = 0xdeadbeef;
    const Word seconds = 0x3f800000;
    BYTE fp[108] = {};
    start_stack();
    __asm {
        push seconds
        lea ecx, owner
        call budget
        lea eax, fp
        fnsave [eax]
    }
    if (node.bad_call || bad_category) return 6;
    std::printf("budget sw=%02x%02x queries=%u categories=%u multiplier=%08x "
                "scratch=%08x,%08x,%08x,%08x,%08x,%08x outputs=%08x,%08x ",
                fp[5], fp[4], node.queries, category_calls, device[0x4c / 4],
                scratch[0], scratch[1], scratch[2], scratch[3], scratch[4], scratch[5],
                owner.words[0x5dc / 4], owner.words[0x5e0 / 4]);
    dump("st0", fp + 28, 10);
    std::printf("\n");
    return 0;
}
