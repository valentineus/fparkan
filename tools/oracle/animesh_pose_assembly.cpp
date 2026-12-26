// AniMesh.dll 0x68a0 and 0x123e0, the native pose and node templates.
// Build from an x86 Native Tools prompt
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools/oracle/animesh_pose_assembly.cpp /Fo:target/oracle/animesh_pose_assembly.obj /Fe:target/oracle/animesh_pose_assembly.exe
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>

using Word = std::uint32_t;
using Byte = unsigned char;
static_assert(sizeof(void*) == 4);

static Word read_word(const Byte* data, unsigned offset) {
    Word word;
    std::memcpy(&word, data + offset, sizeof(word));
    return word;
}
static void print_words(const Byte* data, unsigned start, unsigned end) {
    for (unsigned at = start; at < end; at += 4) std::printf("\t%08x", read_word(data, at));
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 1;
    const HMODULE image = load_gog_animesh_image(argv[1]);
    if (!image) return 2;
    auto* base = reinterpret_cast<Byte*>(image);
    using Init = void (__cdecl*)();
    using Mesh = void* (__thiscall*)(void*, Word);
    using Node = void (__thiscall*)(void*, Word, Word, Word, Word);
    reinterpret_cast<Init>(base + 0x131d0)();
    reinterpret_cast<Init>(base + 0x7b70)();
    reinterpret_cast<Init>(base + 0x7cd0)();
    alignas(4) std::array<Byte, 0x300> mesh;
    mesh.fill(0xa5);
    reinterpret_cast<Mesh>(base + 0x68a0)(mesh.data(), 0x12345678);
    std::printf("M\t%08x\t%08x", read_word(mesh.data(), 0x150), unsigned(mesh[0x154]));
    print_words(mesh.data(), 0x158, 0x164);
    print_words(mesh.data(), 0x164, 0x1a4);
    print_words(mesh.data(), 0x1e4, 0x200);
    std::printf("\n");
    for (Word component : {0u, 7u, 16u}) {
        alignas(4) std::array<Byte, 0x130> node;
        node.fill(0xa5);
        reinterpret_cast<Node>(base + 0x123e0)(node.data(), component, 0x12345678,
                                                0x08000000, 0x11223344);
        if (read_word(node.data(), 8) != 0xa5a5a5a5 ||
            read_word(node.data(), 0x0c) != 0xa5a5a5a5 ||
            read_word(node.data(), 0x1c) != 0 ||
            read_word(node.data(), 0x124) != 0x3f800000 ||
            read_word(node.data(), 0x12c) != 0x11223344) {
            FreeLibrary(image);
            return 3;
        }
        std::printf("T");
        print_words(node.data(), 0, 0x130);
        std::printf("\n");
    }
    FreeLibrary(image);
    return 0;
}
