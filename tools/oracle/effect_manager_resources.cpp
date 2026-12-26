// MSVC x86, /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the GOG AniMesh.dll and --resize. The native CRT owns both allocations.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr Word old_address = 0x300000, new_address = 0x400000;
constexpr size_t data_size = 4096;
struct Input {
    Word mode, tag, present, length, capacity, requested;
    std::array<BYTE, data_size> data;
};
struct Output {
    std::array<Word, 4> header;
    std::array<BYTE, data_size> data;
};
static_assert(sizeof(Input) == 4120 && sizeof(Output) == 4112);

// A single sequence preserves the process-wide catalog between calls.
constexpr size_t catalog_steps = 1024, catalog_rows = 2;
struct CatalogInput { Word present; std::array<BYTE, 32> archive, name; };
struct CatalogRow {
    std::array<BYTE, 64> key;
    Word archive, payload, length, references, hash;
};
struct CatalogSnapshot { Word result; std::array<Word, 20> headers; std::array<CatalogRow, catalog_rows> rows; };
using CatalogRequest = std::array<CatalogInput, catalog_steps>;
using CatalogResponse = std::array<CatalogSnapshot, catalog_steps>;
static_assert(sizeof(CatalogInput) == 68 && sizeof(CatalogRow) == 84 && sizeof(CatalogSnapshot) == 252);

static Word hash_bytes(const BYTE* data, Word length) {
    Word hash = 2166136261u;
    for (Word i = 0; i < length; ++i) hash = (hash ^ data[i]) * 16777619u;
    return hash;
}

static bool catalog_sequence(const BYTE* image, const CatalogRequest& input, CatalogResponse& output) {
    auto word = [image](Word rva) { return *reinterpret_cast<const Word*>(image + rva); };
    if (word(0x238e8) != 0) return false;
    using Open = Word (__stdcall*)(Word*, const char*, const char*);
    using Construct = Word (__thiscall*)(Word*, Word);
    std::array<Word, 0xb8 / 4> manager{};
    const Word base = reinterpret_cast<Word>(image);
    if (reinterpret_cast<Construct>(const_cast<BYTE*>(image) + 0x3ae0)(manager.data(), 0) !=
        reinterpret_cast<Word>(manager.data())) return false;
    const auto open = reinterpret_cast<Open>(const_cast<BYTE*>(image) + 0x4320);
    constexpr Word offsets[] = {0x238e0, 0x238f0, 0x23900, 0x23910, 0x23920};
    for (size_t step = 0; step < catalog_steps; ++step) {
        const auto& in = input[step];
        if (in.present > 3 || !std::memchr(in.archive.data(), 0, 32) || !std::memchr(in.name.data(), 0, 32)) return false;
        auto& out = output[step];
        out = {};
        out.result = open(manager.data(), in.present & 1 ? reinterpret_cast<const char*>(in.archive.data()) : nullptr,
                          in.present & 2 ? reinterpret_cast<const char*>(in.name.data()) : nullptr);
        for (size_t i = 0; i < std::size(offsets); ++i) {
            const Word table = word(offsets[i]);
            if (table < base || table >= base + 0x30000) return false;
            out.headers[i * 4] = table - base;
            out.headers[i * 4 + 1] = word(offsets[i] + 4) != 0;
            out.headers[i * 4 + 2] = word(offsets[i] + 8);
            out.headers[i * 4 + 3] = word(offsets[i] + 12);
        }
        const Word count = out.headers[2];
        if (count > catalog_rows) return false;
        for (size_t i = 0; i < std::size(offsets); ++i) if (out.headers[i * 4 + 2] != count) return false;
        const auto* names = reinterpret_cast<const BYTE*>(word(0x238e4));
        const auto* archives = reinterpret_cast<const Word*>(word(0x238f4));
        const auto* payloads = reinterpret_cast<const Word*>(word(0x23904));
        const auto* lengths = reinterpret_cast<const Word*>(word(0x23914));
        const auto* refs = reinterpret_cast<const Word*>(word(0x23924));
        for (Word row = 0; row < count; ++row) {
            auto& dst = out.rows[row];
            for (Word half = 0; half < 2; ++half) {
                const BYTE* src = names + row * 64 + half * 32;
                const auto* end = static_cast<const BYTE*>(std::memchr(src, 0, 32));
                if (!end) return false;
                std::memcpy(dst.key.data() + half * 32, src, static_cast<size_t>(end - src) + 1);
            }
            dst.archive = archives[row] != 0;
            dst.payload = payloads[row] != 0;
            dst.length = lengths[row];
            dst.references = refs[row];
            if (dst.payload) {
                if (dst.length > 64 * 1024 * 1024) return false;
                dst.hash = hash_bytes(reinterpret_cast<const BYTE*>(payloads[row]), dst.length);
            }
        }
    }
    return true;
}

static bool run(const BYTE* image, const Input& in, Output& out, bool describe = false) {
    if (in.mode > 1 || in.present > 1 || in.capacity > 64 || in.length > in.capacity ||
        (!in.present && in.length) || (in.requested > 60 && in.requested != 0xffffffff)) return false;
    using New = void* (__cdecl*)(size_t);
    using Delete = void (__cdecl*)(void*);
    using Resize = Word (__thiscall*)(Word*, Word);
    const auto allocate = reinterpret_cast<New>(const_cast<BYTE*>(image) + 0x14854);
    const auto release = reinterpret_cast<Delete>(const_cast<BYTE*>(image) + 0x14849);
    void* old = in.present ? allocate(data_size) : nullptr;
    if (in.present && !old) return false;
    if (old) std::memcpy(old, in.data.data(), data_size);
    std::array<Word, 4> header{in.tag, reinterpret_cast<Word>(old), in.length, in.capacity};
    const Word eax = reinterpret_cast<Resize>(const_cast<BYTE*>(image) + (in.mode ? 0x5000 : 0x4f60))(
        header.data(), in.requested);
    const Word current = header[1];
    if (describe) {
        std::printf("mode=%u old=%08x length=%u cap=%u requested=%u current=%08x eax=%08x\n",
                    in.mode, reinterpret_cast<Word>(old), in.length, in.capacity, in.requested, current, eax);
    }
    const bool grown = current && current != reinterpret_cast<Word>(old);
    const Word capacity = (in.requested & ~3u) + 4;
    if ((capacity > in.capacity) != grown) return false;
    if (header[0] != in.tag || header[2] != in.requested ||
        header[3] != (grown ? capacity : in.capacity)) return false;
    out = {};
    out.header = {header[0], current ? (grown ? new_address : old_address) : 0, header[2], header[3]};
    if (current) {
        const auto* data = reinterpret_cast<const BYTE*>(current);
        if (!grown) {
            std::memcpy(out.data.data(), data, data_size);
        } else {
            const Word unit = in.mode ? 4 : 64;
            std::memcpy(out.data.data(), data, in.length * unit);
            if (!in.mode) {
                for (Word row = in.length; row < capacity; ++row) {
                    out.data[row * unit] = data[row * unit];
                    out.data[row * unit + 0x20] = data[row * unit + 0x20];
                }
            }
        }
        release(reinterpret_cast<void*>(current));
    }
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 2;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    const auto ani = load_gog_animesh_image(argv[1]);
    const auto image = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Effect.dll"));
    if (!ani || !image) return 3;
    if (!std::wcscmp(argv[2], L"--describe")) {
        for (Word mode = 0; mode < 2; ++mode) {
            for (const auto input : {Input{mode, 0, 0, 0, 0, 0, {}},
                                     Input{mode, 0, 1, 2, 4, 1, {}},
                                     Input{mode, 0, 1, 2, 4, 4, {}}}) {
                Output out{};
                if (!run(image, input, out, true)) return 5;
            }
        }
        return 0;
    }
    if (!std::wcscmp(argv[2], L"--catalog")) {
        if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
        static CatalogRequest input;
        static CatalogResponse output;
        if (std::fread(&input, 1, sizeof(input), stdin) != sizeof(input) ||
            !catalog_sequence(image, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
        return std::fflush(stdout) ? 6 : 0;
    }
    if (std::wcscmp(argv[2], L"--resize")) return 2;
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
