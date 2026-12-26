// MSVC x86 /std:c++17 /EHsc /W4 /WX /Od /MT /arch:IA32.
// A cold sequence uses the licensed sound archive and a typed Sound receiver.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Key = std::array<BYTE, 64>;
using Find = Word (__thiscall*)(Word*, const BYTE*, Word);
using Retire = Word (__thiscall*)(Word*, Word);
using Construct = Word (__thiscall*)(Word*, Word);
using Free = void (__cdecl*)(void*);
constexpr size_t steps = 64, max_rows = steps, max_catalog = 2;
struct Input { Word op, key, mode, raw, scratch, selector, mutate; };
struct CatalogRow { Key key; Word archive, payload, length, references, hash; };
struct Output {
    Word result, initialized, headers[5][4], manager[3], calls, flags, payload, callback_count;
    Key key;
    CatalogRow catalog[max_catalog];
    Word rows[max_rows][3];
};
using Request = std::array<Input, steps>;
using Response = std::array<Output, steps>;
static_assert(sizeof(Input) == 28 && sizeof(CatalogRow) == 84 && sizeof(Output) == 1116);

struct Provider {
    void** table;
    Word* manager;
    Key* key;
    const Input* input;
    Output* output;
};

static Word __stdcall create_sound(Provider* self, Word count, const Word* args) {
    if (count != 1) return 0;
    auto& out = *self->output;
    ++out.calls;
    out.flags = args[1];
    out.payload = args[0] != 0;
    out.callback_count = self->manager[0x8c / 4];
    if (self->input->mutate) {
        constexpr char replacement[] = "exp_tree.wav";
        std::memset(self->key->data() + 32, 0, 32);
        std::memcpy(self->key->data() + 32, replacement, sizeof(replacement));
    }
    return self->input->raw;
}

static Key make_key(Word which) {
    const char* archive = which == 4 ? "__fparkan_missing__.lib" : which == 5 ? "" :
        which == 1 ? "SOUNDS.LIB" : "sounds.lib";
    const char* name = which == 1 ? "HIT_SHLD.WAV" : which == 2 ? "exp_tree.wav" :
        which == 3 ? "__fparkan_missing__.wav" : which == 6 ? "" : "hit_shld.wav";
    Key key{};
    std::memcpy(key.data(), archive, std::strlen(archive) + 1);
    std::memcpy(key.data() + 32, name, std::strlen(name) + 1);
    return key;
}

static Word find_with_scratch(Find entry, Word* manager, const BYTE* key, Word mode, Word scratch) {
    Word result;
    __asm {
        sub esp, 32
        mov edx, scratch
        mov dword ptr [esp+12], edx
        add esp, 32
        push mode
        push key
        mov ecx, manager
        call entry
        mov result, eax
    }
    return result;
}

static Word hash_bytes(const BYTE* data, Word length) {
    Word hash = 2166136261u;
    for (Word i = 0; i < length; ++i) hash = (hash ^ data[i]) * 16777619u;
    return hash;
}

static bool run(const BYTE* image, const Request& input, Response& output) {
    const auto word = [image](Word at) { return *reinterpret_cast<const Word*>(image + at); };
    const auto construct = reinterpret_cast<Construct>(const_cast<BYTE*>(image) + 0x3ae0);
    const auto find = reinterpret_cast<Find>(const_cast<BYTE*>(image) + 0x65a0);
    const auto retire = reinterpret_cast<Retire>(const_cast<BYTE*>(image) + 0x6950);
    const auto release = reinterpret_cast<Free>(const_cast<BYTE*>(image) + 0x14849);
    std::array<Word, 0xb8 / 4> manager{};
    if (construct(manager.data(), 0) != reinterpret_cast<Word>(manager.data()) || word(0x23b58) & 1) return false;
    std::array<void*, 10> table{};
    table[0x24 / 4] = reinterpret_cast<void*>(create_sound);
    Provider provider{table.data(), manager.data(), nullptr, nullptr, nullptr};
    manager[0x2c / 4] = reinterpret_cast<Word>(&provider);
    constexpr Word headers[] = {0x23d78, 0x23d88, 0x23d98, 0x23da8, 0x23db8};
    for (size_t step = 0; step < steps; ++step) {
        const auto& in = input[step];
        if (in.op > 2 || in.key > 7 || (in.mutate && in.key == 7)) return false;
        auto& out = output[step];
        out = {};
        Key key = make_key(in.key);
        const Word catalog_count = word(0x23d80);
        if (catalog_count > max_catalog) return false;
        const auto* keys = reinterpret_cast<const BYTE*>(word(0x23d7c));
        const BYTE* raw_key = in.key == 7 && catalog_count ? keys + (in.selector % catalog_count) * 64 : key.data();
        provider.key = &key;
        provider.input = &in;
        provider.output = &out;
        if (in.op == 0) {
            out.result = find_with_scratch(find, manager.data(), raw_key, in.mode, in.scratch);
        } else if (in.op == 1) {
            const Word count = manager[0x8c / 4];
            const auto* rows = reinterpret_cast<const Word*>(manager[0x88 / 4]);
            const Word handle = count && (in.selector & 1) ? rows[(in.selector >> 1) % count * 3 + 2] : in.raw;
            out.result = retire(manager.data(), handle);
        } else {
            auto* refs = reinterpret_cast<Word*>(word(0x23dbc));
            const Word index = in.selector;
            out.result = index < catalog_count ? refs[index] : 0xffffffff;
            if (index < catalog_count) refs[index] = 0;
        }
        out.key = key;
        out.initialized = image[0x23b58];
        for (size_t i = 0; i < std::size(headers); ++i) {
            const Word table_word = word(headers[i]);
            out.headers[i][0] = table_word ? table_word - reinterpret_cast<Word>(image) : 0;
            out.headers[i][1] = word(headers[i] + 4) != 0;
            out.headers[i][2] = word(headers[i] + 8);
            out.headers[i][3] = word(headers[i] + 12);
        }
        const Word count = word(0x23d80);
        if (count > max_catalog) return false;
        const auto* names = reinterpret_cast<const BYTE*>(word(0x23d7c));
        const auto* archives = reinterpret_cast<const Word*>(word(0x23d8c));
        const auto* payloads = reinterpret_cast<const Word*>(word(0x23d9c));
        const auto* lengths = reinterpret_cast<const Word*>(word(0x23dac));
        const auto* refs = reinterpret_cast<const Word*>(word(0x23dbc));
        for (Word i = 0; i < count; ++i) {
            auto& row = out.catalog[i];
            std::memcpy(row.key.data(), names + i * 64, 64);
            row.archive = archives[i] != 0;
            row.payload = payloads[i] != 0;
            row.length = lengths[i];
            row.references = refs[i];
            if (row.payload) {
                if (row.length > 64 * 1024 * 1024) return false;
                row.hash = hash_bytes(reinterpret_cast<const BYTE*>(payloads[i]), row.length);
            }
        }
        out.manager[0] = manager[0x88 / 4] != 0;
        out.manager[1] = manager[0x8c / 4];
        out.manager[2] = manager[0x90 / 4];
        if (out.manager[1] > max_rows) return false;
        const auto* rows = reinterpret_cast<const Word*>(manager[0x88 / 4]);
        for (Word i = 0; i < out.manager[1]; ++i)
            std::memcpy(out.rows[i], rows + i * 3, 12);
    }
    // The registered native atexit callback owns the catalog arrays.
    release(reinterpret_cast<void*>(manager[0x88 / 4]));
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 2;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    if (!load_gog_animesh_image(argv[1])) return 3;
    const auto* image = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Effect.dll"));
    if (!image || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    static Request input;
    static Response output;
    if (std::fread(&input, 1, sizeof(input), stdin) != sizeof(input) || !run(image, input, output) ||
        std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    return std::fflush(stdout) ? 6 : 0;
}
