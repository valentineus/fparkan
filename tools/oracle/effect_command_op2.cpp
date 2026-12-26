// MSVC x86 /std:c++17 /EHsc /W4 /WX /Od /MT /arch:IA32.
// One cold Effect process per packet, with real licensed resource archives.
#include "gog_animesh.h"
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Registers = std::array<std::array<BYTE, 10>, 8>;
struct X87Image { Word cw, sw, tw, pointers[4]; Registers registers; };
struct Input { Word name, override_mode, mode, special, seed, raw, actions, replacement, scratch, flags; };
struct FloatState { Word control, status, tags, mxcsr; Registers registers; };
struct Output {
    Word destroy_result, create[4], stops, stop[2][5], manager[6], alternate[3];
    std::array<Word, 0xa0 / 4> initialized, destroyed;
    FloatState after_init, after_destroy;
};
static_assert(sizeof(Input) == 40 && sizeof(X87Image) == 108 && sizeof(FloatState) == 96);
static_assert(sizeof(Output) == 612);
using Construct = Word (__thiscall*)(Word*, Word);
using Open = Word (__stdcall*)(Word*, const char*, const char*);
using Initialize = void (__fastcall*)(Word*, Word*, Word*);
using Destroy = Word (__thiscall*)(Word*, Word);
using Free = void (__cdecl*)(void*);

struct Receiver;
struct Context {
    const Input* input;
    Output* output;
    Word* command;
    Word* manager;
    Word* alternate;
    Receiver* replacement;
    bool destroying;
    const BYTE* image;
    Word* descriptor;
};
struct Receiver { void** table; Context* context; Word id; };
static Word receiver_id(const Context& c, Word value) {
    if (!value) return 0;
    auto* original = reinterpret_cast<Receiver*>(c.manager[0x2c / 4]);
    if (value == reinterpret_cast<Word>(original)) return 0x1001;
    if (value == reinterpret_cast<Word>(c.replacement)) return 0x1002;
    return value;
}
static Word manager_id(const Context& c, Word value) {
    if (value == reinterpret_cast<Word>(c.manager)) return 0x2001;
    if (value == reinterpret_cast<Word>(c.alternate)) return 0x2002;
    return value;
}
static Word __stdcall create_sound(Receiver* receiver, Word count, const Word* args) {
    auto& c = *receiver->context;
    auto& out = *c.output;
    out.create[0]++;
    out.create[1] = args[1];
    out.create[2] = count == 1 && args[0] != 0;
    out.create[3] = c.manager[0x8c / 4];
    if (c.input->actions & 1) c.command[0x18 / 4] = reinterpret_cast<Word>(c.replacement);
    return c.input->raw;
}
static Word __stdcall stop_sound(Receiver* receiver, Word handle) {
    auto& c = *receiver->context;
    auto& out = *c.output;
    const Word index = out.stops++;
    if (index < 2) {
        out.stop[index][0] = receiver->id;
        out.stop[index][1] = handle;
        out.stop[index][2] = c.command[0x9c / 4];
        out.stop[index][3] = c.command[0] == reinterpret_cast<Word>(c.image + 0x1f048) ? 1 : 0;
        out.stop[index][4] = manager_id(c, c.command[0x20 / 4]);
    }
    if (c.destroying && (c.input->actions & 2)) {
        c.command[0x98 / 4] = c.input->replacement;
        c.command[0x20 / 4] = reinterpret_cast<Word>(c.alternate);
    }
    return 0x12345678;
}

// Seed the caller's retained word at the location used by +0x65a0.
static void initialize_with_scratch(Initialize entry, Word* command, Word* manager, Word scratch) {
    __asm {
        mov eax, scratch
        mov dword ptr [esp-38h], eax
        push 0
        mov ecx, command
        mov edx, manager
        call entry
    }
}

static void normalize(const Context& c, std::array<Word, 0xa0 / 4>& out) {
    std::memcpy(out.data(), c.command, 0xa0);
    const Word table = out[0];
    if (table == reinterpret_cast<Word>(c.image + 0x1f048)) out[0] = 0x1f048;
    if (table == reinterpret_cast<Word>(c.image + 0x1e1e0)) out[0] = 0x1e1e0;
    out[0x18 / 4] = receiver_id(c, out[0x18 / 4]);
    out[0x20 / 4] = manager_id(c, out[0x20 / 4]);
    if (out[0x24 / 4] == reinterpret_cast<Word>(c.descriptor)) out[0x24 / 4] = 0x3000;
}
static void capture(FloatState& out, X87Image& image) {
    Word csr;
    auto* const destination = &image;
    __asm { mov eax, destination }
    __asm { fnsave [eax] }
    __asm { stmxcsr csr }
    out.control = image.cw & 0xffff;
    out.status = image.sw & 0xffff;
    out.tags = image.tw & 0xffff;
    out.mxcsr = csr;
    out.registers = image.registers;
}
static bool run(const BYTE* effect, const Input& in, Output& out) {
    if (in.name > 1 || in.override_mode > 1 || in.special > 2 || in.actions > 15 || in.flags != 0) return false;
    const auto construct = reinterpret_cast<Construct>(const_cast<BYTE*>(effect) + 0x3ae0);
    const auto open = reinterpret_cast<Open>(const_cast<BYTE*>(effect) + 0x4320);
    const auto initialize = reinterpret_cast<Initialize>(const_cast<BYTE*>(effect) + 0x12d10);
    const auto destroy = reinterpret_cast<Destroy>(const_cast<BYTE*>(effect) + 0x12cc0);
    const auto release = reinterpret_cast<Free>(const_cast<BYTE*>(effect) + 0x14849);
    std::array<Word, 0xb8 / 4> manager{}, alternate{};
    if (construct(manager.data(), 0) != reinterpret_cast<Word>(manager.data())) return false;
    const char* names[] = {"eng_rm_01", "step_rm"};
    const Word resource = open(manager.data(), "effects.rlb", names[in.name]);
    if (resource == 0xffffffff) return false;
    const auto* entries = *reinterpret_cast<const Word* const*>(effect + 0x23904);
    const auto* source = reinterpret_cast<const Word*>(entries[resource]) + 15;
    if ((source[0] & 0xff) != 2) return false;
    std::array<Word, 0x94 / 4> descriptor{};
    std::copy_n(source, descriptor.size(), descriptor.begin());
    if (in.override_mode) descriptor[1] = in.mode;
    if (in.special == 1) {
        descriptor[0x10 / 4] = 0x80000000;
        descriptor[0x1c / 4] = 1;
        descriptor[0x40 / 4] = 0x7fa12345;
        descriptor[0x44 / 4] = 0xff800000;
        descriptor[0x48 / 4] = 0x80000000;
        descriptor[0x4c / 4] = 0;
    } else if (in.special == 2) {
        Word seed = in.seed;
        for (Word i = 0x10 / 4; i <= 0x4c / 4; ++i) {
            seed = seed * 1664525u + 1013904223u;
            constexpr Word values[] = {0, 0x80000000, 1, 0x807fffff, 0x7f800000,
                0xff800000, 0x7f812345, 0xffc56789, 0x3f800000, 0xbf400000};
            descriptor[i] = values[(seed >> 16) % std::size(values)];
        }
    }
    if (in.actions & 8) {
        auto* name = reinterpret_cast<BYTE*>(descriptor.data()) + 0x54 + 32;
        std::memset(name, 0, 32);
        constexpr char missing[] = "__fparkan_missing__.wav";
        std::memcpy(name, missing, sizeof(missing));
    }
    std::array<Word, 0xa0 / 4 + 2> storage{};
    storage.fill(0xa5a5a5a5);
    Word* command = storage.data() + 1;
    command[0x24 / 4] = reinterpret_cast<Word>(descriptor.data());
    std::array<void*, 10> table{};
    table[0x1c / 4] = reinterpret_cast<void*>(stop_sound);
    table[0x24 / 4] = reinterpret_cast<void*>(create_sound);
    Context context{&in, &out, command, manager.data(), alternate.data(), nullptr, false, effect, descriptor.data()};
    Receiver original{table.data(), &context, 0x1001}, replacement{table.data(), &context, 0x1002};
    context.replacement = &replacement;
    manager[0x2c / 4] = reinterpret_cast<Word>(&original);
    manager[0x20 / 4] = 0x2345;
    std::array<Word, 3> alternate_row{0xffffffff, 0x76543201, in.replacement};
    alternate[0x88 / 4] = reinterpret_cast<Word>(alternate_row.data());
    alternate[0x8c / 4] = alternate[0x90 / 4] = 1;
    alignas(16) BYTE saved[512];
    X87Image initial{0x007f, 0, 0xffff, {}, {}}, after{}, final{};
    const Word csr = 0x1f80;
    __asm { fxsave saved }
    __asm { frstor initial }
    __asm { ldmxcsr csr }
    initialize_with_scratch(initialize, command, manager.data(), in.scratch);
    capture(out.after_init, after);
    __asm { frstor after }
    normalize(context, out.initialized);
    if (in.actions & 4) command[0x18 / 4] = 0;
    context.destroying = true;
    out.destroy_result = destroy(command, in.flags) == reinterpret_cast<Word>(command) ? 0x4000 : 0;
    capture(out.after_destroy, final);
    __asm { fxrstor saved }
    normalize(context, out.destroyed);
    out.manager[0] = manager[0x88 / 4] != 0;
    out.manager[1] = manager[0x8c / 4];
    out.manager[2] = manager[0x90 / 4];
    if (out.manager[1] > 1) return false;
    if (out.manager[1]) std::memcpy(out.manager + 3, reinterpret_cast<const void*>(manager[0x88 / 4]), 12);
    std::copy(alternate_row.begin(), alternate_row.end(), out.alternate);
    if (storage.front() != 0xa5a5a5a5 || storage.back() != 0xa5a5a5a5) return false;
    release(reinterpret_cast<void*>(manager[0x88 / 4]));
    release(reinterpret_cast<void*>(manager[0x78 / 4]));
    return true;
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 2;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    if (!load_gog_animesh_image(argv[1])) return 3;
    const auto* effect = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Effect.dll"));
    if (!effect || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    Input in{};
    Output out{};
    if (std::fread(&in, 1, sizeof(in), stdin) != sizeof(in) || !run(effect, in, out) ||
        std::fwrite(&out, 1, sizeof(out), stdout) != sizeof(out)) return 5;
    return std::fflush(stdout) ? 6 : 0;
}
