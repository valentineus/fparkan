// Isolated AniMesh.dll RVA 0x12560 using the loaded Ngi32 FastProc table.
// Build from the repository root in an x86 Native Tools command prompt.
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\animesh_pose_matrix.cpp /Fe:target\tmp\animesh-pose-matrix.exe /Fo:target\tmp\animesh-pose-matrix.obj
// target\tmp\animesh-pose-matrix.exe "%FPARKAN_GOG_ROOT%\AniMesh.dll"

#include "gog_animesh.h"
#include <cstdint>
#include <cstdio>
#include <cstring>

using Word = std::uint32_t;
using Entry = Word (__thiscall*)(void*, Word, Word, Word, Word*);
struct Key { Word position[3], frame; std::int16_t wxyz[4]; };
using Quat = std::array<std::int16_t, 4>;
using Scratch = std::array<Word, 14>;

struct Case {
    const char* name;
    Word a, b, weight;
    Quat second_quaternion;
    const Scratch* scratch{};
};

struct FpuImage { unsigned char bytes[108]; };
alignas(16) static unsigned char host_fp[512], result_fp[512];
static unsigned short cw = 0x007f;
static Word csr = 0x1f80;

static void print_registers(const unsigned char* data, size_t size) {
    for (size_t byte = 0; byte < size; ++byte) std::printf("%02x", unsigned(data[byte]));
}

static __declspec(noinline) Word invoke(Entry entry, Word* receiver, Word a, Word b, Word weight,
                                        Word* destination, const Word* scratch,
                                        FpuImage& snapshot, bool& stack_address) {
    Word returned, call_stack;
    auto* snapshot_bytes = snapshot.bytes;
    __asm {
        fxsave host_fp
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
        fldcw cw
        ldmxcsr csr
        mov call_stack, esp
        mov esi, scratch
        test esi, esi
        jz arguments
        // Initialize the two aligned quaternion temporaries and two positions
        // exactly where this x86 call frame will leave them untouched.
        mov eax, esp
        sub esp, 100h
        lea edi, [eax-64h]
        and edi, -16
        add edi, 10h
        mov ecx, 4
        rep movsd
        lea edi, [eax-88h]
        and edi, -16
        add edi, 10h
        mov ecx, 4
        rep movsd
        lea edi, [eax-0c0h]
        mov ecx, 3
        rep movsd
        lea edi, [eax-0cch]
        mov ecx, 3
        rep movsd
        mov esp, eax
    arguments:
        push destination
        push weight
        push b
        push a
        mov ecx, receiver
        call entry
        mov returned, eax
        fxsave result_fp
        mov ecx, snapshot_bytes
        fnsave [ecx]
        fxrstor host_fp
    }
    stack_address = returned == call_stack - 0xec;
    return returned;
}

static bool run(Entry entry, const Case& input, Word& length_cell) {
    alignas(16) std::array<Word, 0x130 / 4> node{};
    alignas(16) std::array<Word, 0xa0 / 4> model{};
    std::uint16_t res1[19]{};
    std::uint16_t res19[8]{};
    const auto q = input.second_quaternion;
    const Key keys[] = {
        {{0x80000000, 0x3f8d5678, 0x40432101}, 0, {32767, 513, -517, 0}},
        {{0x40a87f01, 0xc0901223, 0x3e1c0d33}, 0x40800000, {q[0], q[1], q[2], q[3]}},
    };
    static_assert(sizeof(Key) == 24);
    res1[3] = 1;
    model[0] = reinterpret_cast<Word>(res1);
    model[0x18 / 4] = reinterpret_cast<Word>(keys);
    model[0x1c / 4] = reinterpret_cast<Word>(res19);
    model[0x9c / 4] = Word(std::size(res19));
    node[0x12c / 4] = reinterpret_cast<Word>(model.data());
    const auto node_before = node;
    const auto model_before = model;
    alignas(16) Word matrix[16];
    for (Word i = 0; i < 16; ++i) matrix[i] = 0x55aa0000 + i;
    const Word a = input.a, b = input.b, weight = input.weight;
    FpuImage snapshot;
    bool stack_address;
    length_cell = 0x12345678;
    const auto* scratch = input.scratch ? input.scratch->data() : nullptr;
    const Word returned = invoke(entry, node.data(), a, b, weight, matrix, scratch, snapshot, stack_address);
    Word out_csr;
    std::memcpy(&out_csr, result_fp + 24, sizeof(out_csr));
    std::printf("%s a=%08x b=%08x weight=%08x eax=", input.name, a, b, weight);
    if (stack_address) std::printf("stack");
    else std::printf("%08x", returned);
    std::printf(" cell=%08x csr=%08x sw=%02x%02x tags=%02x%02x matrix=", length_cell, out_csr,
        unsigned(snapshot.bytes[5]), unsigned(snapshot.bytes[4]), unsigned(snapshot.bytes[9]), unsigned(snapshot.bytes[8]));
    for (unsigned i = 0; i < 16; ++i) std::printf("%s%08x", i ? "," : "", matrix[i]);
    std::printf(" st=");
    print_registers(snapshot.bytes + 28, 80);
    std::puts("");
    return node == node_before && model == model_before;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 1;
    auto* image = reinterpret_cast<BYTE*>(load_gog_animesh_image(argv[1]));
    if (!image) return 2;
    auto* ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"NGI32.dll"));
    auto** fast = *reinterpret_cast<void***>(image + 0x200f4);
    if (!ngi || !fast || fast[0x38 / 4] != ngi + 0x1d830 ||
        fast[0x44 / 4] != ngi + 0x15d80 || fast[0x58 / 4] != ngi + 0x15d80) return 3;
    const auto init = reinterpret_cast<void (__cdecl*)()>(image + 0x13030);
    init();
    const auto call = reinterpret_cast<Entry>(image + 0x12560);
    auto& length_cell = *reinterpret_cast<Word*>(ngi + 0x3722c);
    constexpr Quat near_quaternion{32767, 611, -518, 1};
    constexpr Quat opposite{-32767, -128, 256, 0};
    constexpr Quat wide_quaternion{0, 32767, 0, 0};
    const Scratch scratch_a{0x3f800000,0,0,0, 0,0x3f800000,0,0,
        0x3f800000,0x40000000,0x40400000, 0x41100000,0x41200000,0x41300000};
    const Scratch scratch_b{0,0x3f800000,0,0, 0x3f800000,0,0,0,
        0xc1000000,0x41000000,0x41000000, 0xbf800000,0x40000000,0x41000000};
    const Case cases[] = {
        {"first_only", 0, 0x40800000, 0, near_quaternion},
        {"second_only", 0, 0x40800000, 0x3f800000, near_quaternion},
        {"negative_a", 0xbf800000, 0x40800000, 0x3e800000, near_quaternion},
        {"negative_b", 0, 0xbf800000, 0x3e800000, near_quaternion},
        {"unordered_weight", 0, 0x40800000, 0x7fc12345, near_quaternion},
        {"both_near", 0, 0x40800000, 0x3e800000, near_quaternion},
        {"both_short_arc", 0, 0x40800000, 0x3f400000, opposite},
        {"both_wide", 0, 0x40800000, 0x3eaaaaab, wide_quaternion},
        {"fractional_second", 0xbf800000, 0x40733333, 0x3f800000, wide_quaternion},
        {"scratch_a", 0xbf800000, 0xbf800000, 0x3e800000, near_quaternion, &scratch_a},
        {"scratch_b", 0xbf800000, 0xbf800000, 0x3e800000, near_quaternion, &scratch_b},
    };
    for (const auto& c : cases) if (!run(call, c, length_cell)) return 4;
    return 0;
}
