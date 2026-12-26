// MSVC x86, /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the GOG AniMesh.dll and --vectors. Allocations use Effect's CRT.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr Word image_base = 0x10000000, object_address = 0x200004;
constexpr Word old_address = 0x300000, new_address = 0x400000;
struct Input {
    Word op, descriptor, source_mode, present, length, capacity, scalar;
    std::array<Word, 42> object;
    std::array<Word, 16> data;
};
struct Output {
    Word result;
    std::array<Word, 42> object;
    std::array<Word, 16> data;
};
static_assert(sizeof(Input) == 260 && sizeof(Output) == 236);

static bool run(const BYTE* image, const Input& in, Output& out) {
    if (in.op > 2 || in.source_mode > 3 || in.present > 1 || in.capacity > 12 ||
        in.length > in.capacity || (!in.present && (in.length || in.capacity > 1))) return false;
    using New = void* (__cdecl*)(size_t);
    using Delete = void (__cdecl*)(void*);
    using Construct = Word (__thiscall*)(Word*);
    using Sound = Word (__thiscall*)(Word*, Word);
    using Append = Word (__thiscall*)(Word*, const Word*);
    const auto allocate = reinterpret_cast<New>(const_cast<BYTE*>(image) + 0x14854);
    const auto release = reinterpret_cast<Delete>(const_cast<BYTE*>(image) + 0x14849);
    out = {};
    out.object = in.object;
    Word* const object = out.object.data() + 1;
    const Word base = reinterpret_cast<Word>(image);
    if (in.op != 2) {
        const Word result = in.op == 0
            ? reinterpret_cast<Construct>(const_cast<BYTE*>(image) + 0x91a0)(object)
            : reinterpret_cast<Sound>(const_cast<BYTE*>(image) + 0x12c90)(object, in.descriptor);
        if (result != reinterpret_cast<Word>(object) || object[0] != base + (in.op ? 0x1f048 : 0x1e1e0)) return false;
        object[0] = image_base + (in.op ? 0x1f048 : 0x1e1e0);
        out.result = object_address;
        return true;
    }
    void* old = in.present ? allocate(sizeof(in.data)) : nullptr;
    if (in.present && !old) return false;
    if (old) std::memcpy(old, in.data.data(), sizeof(in.data));
    object[1] = reinterpret_cast<Word>(old);
    object[2] = in.length;
    object[3] = in.capacity;
    const Word* sources[] = {&in.scalar, object + 2, object + 3, object};
    out.result = reinterpret_cast<Append>(const_cast<BYTE*>(image) + 0x88c0)(object, sources[in.source_mode]);
    const Word current = object[1];
    const bool grown = current && current != reinterpret_cast<Word>(old);
    if (((in.length + 2) > in.capacity) != grown || out.result != in.length) return false;
    object[1] = current ? (grown ? new_address : old_address) : 0;
    const auto* data = reinterpret_cast<const Word*>(current);
    const Word count = grown ? in.length + 1 : 16;
    if (count) std::memcpy(out.data.data(), data, count * sizeof(Word));
    if (current) release(reinterpret_cast<void*>(current));
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--vectors")) return 2;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    const auto ani = load_gog_animesh_image(argv[1]);
    const auto image = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Effect.dll"));
    if (!ani || !image) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Input in;
        const auto size = std::fread(&in, 1, sizeof(in), stdin);
        if (!size && std::feof(stdin)) break;
        Output out{};
        if (size != sizeof(in) || !run(image, in, out) ||
            std::fwrite(&out, 1, sizeof(out), stdout) != sizeof(out)) return 5;
    }
    return std::fflush(stdout) ? 6 : 0;
}
