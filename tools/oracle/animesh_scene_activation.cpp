// AniMesh.dll +0x1a80. Controlled virtual receivers expose live slot reads.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = uint32_t;
using Registers = std::array<BYTE, 80>;
using Scene = std::array<BYTE, 0x188>;
constexpr std::array<Word, 11> offsets{
    0x140, 0x174, 0x16c, 0x170, 0x158, 0x15c, 0x178, 0x184, 0x17c, 0x180, 0x150
};
constexpr Word absent = 0xffff'ffff;

struct Fp {
    Word control, status, tags, mxcsr;
    Registers st;
};
struct Request {
    std::array<Word, 11> slots;
    Word source, query_result, query_write, query_output, query_slot, query_receiver;
    Word notify_at, notify_slot, notify_receiver;
    std::array<Word, 3> results;
    std::array<Word, 4> operands;
    Word arithmetic, calls;
    std::array<Word, 2> payloads, entry_eax;
    Word cell;
    Fp fp;
};
struct Event {
    Word kind, receiver, edx, argument, returned, cell;
    Fp fp;
};
struct Response {
    std::array<Word, 2> eax;
    Word event_count;
    std::array<Event, 24> events;
    Scene scene;
    std::array<Word, 3> receiver_calls;
    Word cell, memory_valid;
    Fp fp;
};
static_assert(sizeof(void*) == 4);
static_assert(sizeof(Fp) == 96 && sizeof(Event) == 120);
static_assert(sizeof(Request) == 232 && sizeof(Response) == 3400);
static_assert(offsetof(Request, fp) == 136 && offsetof(Response, scene) == 2892);

template<class T>
T get(const BYTE* p, size_t offset) {
    T value;
    std::memcpy(&value, p + offset, sizeof(value));
    return value;
}
template<class T>
void put(BYTE* p, size_t offset, const T& value) {
    std::memcpy(p + offset, &value, sizeof(value));
}

Fp decode_fp(const BYTE* image, Word mxcsr) {
    Fp fp{get<uint16_t>(image, 0), get<uint16_t>(image, 4), get<uint16_t>(image, 8), mxcsr, {}};
    std::memcpy(fp.st.data(), image + 28, fp.st.size());
    return fp;
}

Fp snapshot_fp() {
    alignas(4) BYTE image[108];
    BYTE* p = image;
    Word mxcsr;
    __asm {
        mov eax, p
        fnsave [eax]
        frstor [eax]
        stmxcsr dword ptr [mxcsr]
    }
    return decode_fp(image, mxcsr);
}

struct Receiver {
    const Word* vtable;
    Word id;
};
struct Fixture {
    const Request* input;
    Response* output;
    alignas(4) Scene scene{};
    std::array<Receiver, 3> receivers{};
    std::array<Word, 1> scene_table{};
    std::array<Word, 3> receiver_table{};
    Word cell = 0, notifications = 0;
    bool valid = true;

    void slot(Word index, Word id) {
        if (index == absent) return;
        if (index >= offsets.size() || id > receivers.size()) { valid = false; return; }
        const Word pointer = id ? reinterpret_cast<Word>(&receivers[id - 1]) : 0;
        put(scene.data(), offsets[index], pointer);
    }

    void event(Word kind, Word id, Word edx, Word argument, Word returned) {
        if (output->event_count >= output->events.size()) { valid = false; return; }
        auto& event = output->events[output->event_count++];
        event.kind = kind;
        event.receiver = id;
        event.edx = edx;
        event.argument = argument;
        event.returned = returned;
        event.cell = cell;
        event.fp = snapshot_fp();
    }

    void arithmetic(Word id) {
        if (!input->arithmetic) return;
        const Word operand = input->operands[id], one = 0x3f80'0000;
        Word result, mxcsr;
        __asm {
            fld dword ptr [operand]
            fadd dword ptr [one]
            fstp dword ptr [result]
            stmxcsr dword ptr [mxcsr]
        }
        mxcsr ^= 0x20;
        __asm { ldmxcsr dword ptr [mxcsr] }
        cell = ((cell << 5) | (cell >> 27)) ^ result ^ id;
    }
};

Fixture* active;

Word __fastcall query(BYTE* scene, Word edx, Word* out) {
    auto& f = *active;
    if (scene != f.scene.data() || edx != 6 ||
        reinterpret_cast<BYTE*>(out) != f.scene.data() + 0x138) {
        f.valid = false;
        return 0;
    }
    const auto& input = *f.input;
    f.event(0, 0, edx, 0x138, input.query_result);
    if (input.query_write) put(f.scene.data(), 0x138, input.query_output);
    f.slot(input.query_slot, input.query_receiver);
    f.arithmetic(0);
    return input.query_result;
}

Word __fastcall notify(Receiver* receiver, Word edx, Word payload) {
    auto& f = *active;
    Word id = 0;
    for (size_t i = 0; i < f.receivers.size(); ++i) {
        if (receiver == &f.receivers[i]) { id = static_cast<Word>(i + 1); break; }
    }
    if (!id || edx != 4) { f.valid = false; return 0; }
    const auto& input = *f.input;
    const Word result = input.results[id - 1];
    f.event(1, id, edx, payload, result);
    ++f.notifications;
    ++f.output->receiver_calls[id - 1];
    if (f.notifications == input.notify_at) f.slot(input.notify_slot, input.notify_receiver);
    f.arithmetic(id);
    return result;
}

Word invoke(BYTE* entry, BYTE* scene, Word payload, Word entry_eax) {
    Word result;
    __asm {
        push payload
        push scene
        mov eax, entry_eax
        mov edx, entry
        call edx
        mov result, eax
    }
    return result;
}

bool compare(BYTE* mesh, const Request& input, Response& output) {
    const auto valid_slot = [](Word index) { return index == absent || index < offsets.size(); };
    const auto valid_id = [](Word id) { return id <= 3; };
    if (input.calls < 1 || input.calls > 2 || input.query_write > 1 || input.arithmetic > 1 ||
        !valid_slot(input.query_slot) || !valid_slot(input.notify_slot) ||
        !valid_id(input.query_receiver) || !valid_id(input.notify_receiver) ||
        input.fp.control != 0x007f || input.fp.status > 0xffff || input.fp.tags > 0xffff ||
        (input.fp.mxcsr & ~0x0000ffbf) != 0) return false;
    for (const auto id : input.slots) if (!valid_id(id)) return false;

    Fixture f{&input, &output};
    f.cell = input.cell;
    f.scene.fill(0xa5);
    f.scene_table[0] = reinterpret_cast<Word>(query);
    f.receiver_table[2] = reinterpret_cast<Word>(notify);
    put(f.scene.data(), 0, f.scene_table.data());
    put(f.scene.data(), 0x138, input.source);
    for (size_t i = 0; i < f.receivers.size(); ++i) {
        f.receivers[i] = {f.receiver_table.data(), static_cast<Word>(i + 1)};
    }
    for (size_t i = 0; i < offsets.size(); ++i) f.slot(static_cast<Word>(i), input.slots[i]);
    const auto receivers_before = f.receivers;
    const auto scene_table_before = f.scene_table;
    const auto receiver_table_before = f.receiver_table;

    alignas(16) BYTE saved[512];
    alignas(4) BYTE image[108]{};
    BYTE* fp_image = image;
    const Word mxcsr = input.fp.mxcsr;
    __asm {
        fxsave saved
        fninit
        mov eax, fp_image
        fnsave [eax]
    }
    put(image, 0, static_cast<uint16_t>(input.fp.control));
    put(image, 4, static_cast<uint16_t>(input.fp.status));
    put(image, 8, static_cast<uint16_t>(input.fp.tags));
    std::memcpy(image + 28, input.fp.st.data(), input.fp.st.size());
    __asm {
        mov eax, fp_image
        frstor [eax]
        ldmxcsr dword ptr [mxcsr]
    }
    active = &f;
    for (Word i = 0; i < input.calls; ++i) {
        output.eax[i] = invoke(mesh + 0x1a80, f.scene.data(), input.payloads[i], input.entry_eax[i]);
    }
    active = nullptr;
    Word final_mxcsr;
    __asm {
        mov eax, fp_image
        fnsave [eax]
        stmxcsr dword ptr [final_mxcsr]
        fxrstor saved
    }
    output.fp = decode_fp(image, final_mxcsr);
    output.cell = f.cell;
    const Word original_table = reinterpret_cast<Word>(f.scene_table.data());
    if (get<Word>(f.scene.data(), 0) != original_table) f.valid = false;
    put(f.scene.data(), 0, Word{0});
    for (size_t i = 0; i < offsets.size(); ++i) {
        const Word pointer = get<Word>(f.scene.data(), offsets[i]);
        Word id = 0;
        if (pointer) {
            for (size_t j = 0; j < f.receivers.size(); ++j) {
                if (pointer == reinterpret_cast<Word>(&f.receivers[j])) {
                    id = static_cast<Word>(j + 1);
                    break;
                }
            }
            if (!id) f.valid = false;
        }
        put(f.scene.data(), offsets[i], id);
    }
    output.scene = f.scene;
    if (std::memcmp(f.receivers.data(), receivers_before.data(), sizeof(f.receivers)) ||
        f.scene_table != scene_table_before || f.receiver_table != receiver_table_before) f.valid = false;
    output.memory_valid = f.valid;
    return f.valid;
}
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const HMODULE mesh = load_gog_animesh_image(argv[1]);
    if (!mesh) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Request input{};
        const size_t bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (!bytes) return std::ferror(stdin) ? 5 : 0;
        if (bytes != sizeof(input)) return 5;
        Response output{};
        if (!compare(reinterpret_cast<BYTE*>(mesh), input, output)) return 6;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 7;
    }
}
