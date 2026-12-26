// MSVC x86 /std:c++17 /EHsc /W4 /WX /Od /MT /arch:IA32.
// Bounded Effect sound array operations. Only defined allocation bytes are
// published in the response. Pointers are normalized to the two fixture blocks.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Allocate = void* (__cdecl*)(size_t);
using Free = void (__cdecl*)(void*);
using Append = Word (__thiscall*)(Word*, const Word*);
using Resize = Word (__thiscall*)(Word*, Word);
using Retire = Word (__thiscall*)(Word*, Word);
using Equal = Word (__fastcall*)(const char*, const char*);
using Construct = Word (__thiscall*)(Word*);
constexpr Word image_base = 0x10000000, old_base = 0x300000, new_base = 0x400000;
struct Input {
    Word op, count, capacity, requested, mode, handle, reserved[2];
    std::array<BYTE, 64> tail;
    std::array<BYTE, 512> data;
    std::array<BYTE, 64> source, other;
};
struct Output { Word result; std::array<Word, 20> header; std::array<BYTE, 512> data; };
static_assert(sizeof(Input) == 736 && sizeof(Output) == 596);

static bool run(const BYTE* image, const Input& in, Output& out) {
    if (in.op > 7 || in.count > in.capacity || in.capacity > 8 || in.count > 6 ||
        in.requested > 7 || in.mode > 1 || (in.op == 4 && in.mode != 0)) return false;
    if (in.op == 4 && (!std::memchr(in.source.data(), 0, 32) || !std::memchr(in.source.data()+32, 0, 32) ||
        !std::memchr(in.other.data(), 0, 32) || !std::memchr(in.other.data()+32, 0, 32))) return false;
    const auto allocate = reinterpret_cast<Allocate>(const_cast<BYTE*>(image) + 0x14854);
    const auto release = reinterpret_cast<Free>(const_cast<BYTE*>(image) + 0x14849);
    const Word stride = in.op == 0 ? 64 : in.op == 1 ? 4 : 12;
    void* old = in.capacity && in.op <= 3 ? allocate(in.capacity * stride) : nullptr;
    if (in.capacity && in.op <= 3 && !old) return false;
    if (old) std::memcpy(old, in.data.data(), in.capacity * stride);
    std::array<Word, 0x100 / 4> manager{};
    auto* header = manager.data() + (in.op == 3 ? 0x84 / 4 : 0);
    header[0] = 0xa5a5a5a5;
    header[1] = reinterpret_cast<Word>(old);
    header[2] = in.count;
    header[3] = in.capacity;
    std::memcpy(header + 4, in.tail.data(), 64);
    const auto* src = in.mode ? header + 2 : reinterpret_cast<const Word*>(in.source.data());
    out = {};
    if (in.op <= 1) {
        const auto append = reinterpret_cast<Append>(const_cast<BYTE*>(image) + (in.op ? 0x6b80 : 0x6ac0));
        out.result = append(header, src);
    } else if (in.op == 2) {
        out.result = reinterpret_cast<Resize>(const_cast<BYTE*>(image) + 0x6c80)(header, in.requested);
    } else if (in.op == 3) {
        out.result = reinterpret_cast<Retire>(const_cast<BYTE*>(image) + 0x6950)(manager.data(), in.handle);
    } else if (in.op == 4) {
        out.result = reinterpret_cast<Equal>(const_cast<BYTE*>(image) + 0x71e0)(
            reinterpret_cast<const char*>(in.source.data()), reinterpret_cast<const char*>(in.other.data()));
    } else {
        constexpr Word entries[] = {0x6990, 0x69b0, 0x6a70};
        const auto construct = reinterpret_cast<Construct>(const_cast<BYTE*>(image) + entries[in.op - 5]);
        if (construct(header) != reinterpret_cast<Word>(header)) return false;
        out.result = 0x200000;
        header[0] = image_base + (in.op == 5 ? 0x1e4f0 : in.op == 6 ? 0x1e4f8 : 0x1e5f8);
    }
    std::memcpy(out.header.data(), header, sizeof(out.header));
    if (in.op <= 3) {
        auto* current = reinterpret_cast<const BYTE*>(header[1]);
        const bool grew = current && current != old;
        out.header[1] = current ? (grew ? new_base : old_base) : 0;
        const Word cap = header[3];
        if (cap > 8) { if (current) release(const_cast<BYTE*>(current)); return false; }
        if (current) {
            if (!grew) std::memcpy(out.data.data(), current, cap * stride);
            else {
                const Word copied = in.count * stride;
                if (copied) std::memcpy(out.data.data(), current, copied);
                if (in.op == 0) for (Word i = 0; i < cap; ++i) {
                    out.data[i*64] = current[i*64]; out.data[i*64+32] = current[i*64+32];
                }
                if (in.op == 2) for (Word i = 0; i < cap; ++i) {
                    out.data[i*12+4] = current[i*12+4];
                    std::memcpy(out.data.data()+i*12+8, current+i*12+8, 4);
                }
                if (in.op <= 1) std::memcpy(out.data.data()+in.count*stride, current+in.count*stride, stride);
            }
            release(const_cast<BYTE*>(current));
        }
    }
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    if (!load_gog_animesh_image(argv[1])) return 2;
    const auto* effect = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Effect.dll"));
    if (!effect || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 3;
    Input input{}; Output output{};
    for (;;) {
        const size_t n = std::fread(&input, 1, sizeof(input), stdin);
        if (n == 0 && std::feof(stdin)) break;
        if (n != sizeof(input) || !run(effect, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 4;
    }
    return std::fflush(stdout) == 0 ? 0 : 5;
}
