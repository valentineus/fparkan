#include "gog_animesh.h"

#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = uint32_t;
using Vec = std::array<Word, 3>;
using Color = std::array<Word, 4>;
using Mesh = std::array<Word, 0x2a0 / 4>;

struct Fp {
    Word control, status, tags, mxcsr;
    std::array<BYTE, 80> st;
};
struct Request {
    Word first, second, mode, factor, change_mask, new_first, new_second;
    Vec vec;
    Color color;
    std::array<Word, 4> eax;
    Fp fp;
};
struct Event {
    Word operation, handle, mode;
    Color words;
    Fp fp;
};
struct Response {
    Word eax, first, second, count, cell_unchanged, mesh_unchanged;
    std::array<Event, 4> events;
    Fp fp;
};
struct Manager {
    const Word* slots;
    Mesh* mesh;
    const Request* input;
    Response* output;
    Word directional_calls;
};

static_assert(sizeof(void*) == 4);
static_assert(sizeof(Fp) == 96 && sizeof(Request) == 168);
static_assert(sizeof(Event) == 124 && sizeof(Response) == 616);
static_assert(offsetof(Request, fp) == 72 && offsetof(Response, fp) == 520);

template<class T>
T get(const BYTE* bytes, size_t offset) {
    T value;
    std::memcpy(&value, bytes + offset, sizeof(value));
    return value;
}

void set_word(BYTE* bytes, size_t offset, uint16_t word) {
    std::memcpy(bytes + offset, &word, sizeof(word));
}

Fp read_fp() {
    alignas(4) BYTE bytes[108];
    BYTE* p = bytes;
    Word mxcsr;
    __asm {
        mov eax, p
        fnsave [eax]
        frstor [eax]
        stmxcsr dword ptr [mxcsr]
    }
    Fp output{get<uint16_t>(bytes, 0), get<uint16_t>(bytes, 4), get<uint16_t>(bytes, 8), mxcsr, {}};
    std::memcpy(output.st.data(), bytes + 28, output.st.size());
    return output;
}

Word __stdcall set_direction(Manager* manager, Word handle, Word mode, Vec words) {
    auto& out = *manager->output;
    const Word event = out.count++;
    if (event >= out.events.size()) return 0;
    out.events[event] = {0x24, handle, mode, {words[0], words[1], words[2], 0}, read_fp()};
    if (manager->directional_calls++ == 0 && (manager->input->change_mask & 1)) {
        (*manager->mesh)[0x264 / 4] = manager->input->new_first;
    }
    if (handle == manager->input->second && (manager->input->change_mask & 2)) {
        (*manager->mesh)[0x268 / 4] = manager->input->new_second;
    }
    return manager->input->eax[event];
}

Word __stdcall set_color(Manager* manager, Word handle, Color words) {
    auto& out = *manager->output;
    const Word event = out.count++;
    if (event >= out.events.size()) return 0;
    out.events[event] = {0x0c, handle, 0, words, read_fp()};
    return manager->input->eax[event];
}

bool run(const BYTE* image, const BYTE* ngi, const Request& input, Response& output) {
    if (input.fp.control != 0x007f || input.fp.status > 0xffff || input.fp.tags > 0xffff ||
        (input.fp.mxcsr & ~0x0000ffbf) != 0 || input.change_mask > 3) return false;
    Mesh mesh;
    mesh.fill(0x5ac5a00);
    std::array<Word, 10> slots{};
    slots[0x24 / 4] = reinterpret_cast<Word>(set_direction);
    slots[0x0c / 4] = reinterpret_cast<Word>(set_color);
    Manager manager{slots.data(), &mesh, &input, &output, 0};
    mesh[0x28 / 4] = reinterpret_cast<Word>(&manager);
    mesh[0x264 / 4] = input.first;
    mesh[0x268 / 4] = input.second;
    const Mesh initial = mesh;
    const Word cell = get<Word>(ngi, 0x3722c);
    alignas(16) BYTE saved[512];
    alignas(4) BYTE fsave[108]{};
    BYTE* p = fsave;
    const Word mxcsr = input.fp.mxcsr;
    __asm {
        fxsave saved
        fninit
        mov eax, p
        fnsave [eax]
    }
    set_word(fsave, 0, static_cast<uint16_t>(input.fp.control));
    set_word(fsave, 4, static_cast<uint16_t>(input.fp.status));
    set_word(fsave, 8, static_cast<uint16_t>(input.fp.tags));
    std::memcpy(fsave + 28, input.fp.st.data(), input.fp.st.size());
    __asm {
        mov eax, p
        frstor [eax]
        ldmxcsr dword ptr [mxcsr]
    }
    using Apply = Word (__stdcall*)(Mesh*, Word, const Vec*, const Color*, Word);
    output.eax = reinterpret_cast<Apply>(image + 0x5a00)(&mesh, input.mode, &input.vec, &input.color, input.factor);
    output.fp = read_fp();
    __asm { fxrstor saved }
    output.first = mesh[0x264 / 4];
    output.second = mesh[0x268 / 4];
    output.cell_unchanged = get<Word>(ngi, 0x3722c) == cell;
    mesh[0x264 / 4] = initial[0x264 / 4];
    mesh[0x268 / 4] = initial[0x268 / 4];
    output.mesh_unchanged = mesh == initial;
    return output.count <= output.events.size();
}
}

namespace binding_probe {
using Num = uint32_t;
using Mesh = std::array<Num, 0x2a0 / 4>;
using Key = std::array<Num, 5>;
using QueueGet = void* (__cdecl*)();
using Register = Num (__stdcall*)(void*, void*, Num, const char*, const char*, Num);
using Lookup = void* (__stdcall*)(void*, Num);
using Bind = Num (__stdcall*)(Mesh*, Key*);

struct Resource {
    const Num* slots;
    std::array<Num, 14> first;
    std::array<Num, 26> second;
    bool invalidate_key;
};

struct Object {
    const Num* slots;
    Resource* resource;
    Num id, iid0d_result;
    bool write;
};

static std::array<Num, 8> calls;
static unsigned next;

static Num __fastcall object_id(Object* object) { return object->id; }
static void __stdcall set_id(Object* object, Num id) { object->id = id; }
static Num __fastcall object_kind(Object*) { return 3; }

static Num __fastcall query(Object* object, Num iid, void** out) {
    if (iid == 0x18) {
        calls[next++] = iid;
        *out = object->resource;
        return 1;
    }
    if (iid == 0x0d) {
        calls[next++] = iid;
        if (object->write) *out = object;
        return object->iid0d_result;
    }
    return 0;
}

static Num* __fastcall field_a(Resource* resource, Key*) {
    calls[next++] = 0x0c;
    return resource->first.data();
}

static Num* __fastcall field_b(Resource* resource, Key* key, Num selector, Num mode) {
    calls[next++] = 0x14;
    calls[next++] = selector;
    calls[next++] = mode;
    if (resource->invalidate_key) (*key)[0] = 0x1300ffff;
    return resource->second.data();
}

int run(const wchar_t* path) {
    const auto ani = reinterpret_cast<BYTE*>(load_gog_animesh_image(path));
    const auto world = GetModuleHandleW(L"World3D.dll");
    if (!ani || !world) return 3;
    const auto create_queue = reinterpret_cast<QueueGet>(GetProcAddress(world, "CreateQueue"));
    if (!create_queue) return 4;
    void* queue = create_queue();
    if (!queue) return 5;
    const auto slots = *static_cast<const Num* const*>(queue);
    const auto register_object = reinterpret_cast<Register>(slots[2]);
    const auto lookup = reinterpret_cast<Lookup>(slots[0x2c / 4]);
    if (reinterpret_cast<Num>(register_object) != reinterpret_cast<Num>(world) + 0x55f0 ||
        reinterpret_cast<Num>(lookup) != reinterpret_cast<Num>(world) + 0x7860) return 6;
    std::array<Num, 6> resource_slots{};
    resource_slots[0x0c / 4] = reinterpret_cast<Num>(field_a);
    resource_slots[0x14 / 4] = reinterpret_cast<Num>(field_b);
    Resource resource{resource_slots.data(), {}, {}, false};
    resource.first[0x34 / 4] = 0x11223344;

    std::array<Num, 12> owner_slots{};
    owner_slots[0] = reinterpret_cast<Num>(query);
    owner_slots[0x24 / 4] = reinterpret_cast<Num>(object_id);
    owner_slots[0x28 / 4] = reinterpret_cast<Num>(set_id);
    owner_slots[0x2c / 4] = reinterpret_cast<Num>(object_kind);
    Object object{owner_slots.data(), &resource, 0, 0, false};
    if (!register_object(queue, &object, 0, nullptr, nullptr, 0) || object.id != 0x13000000 ||
        lookup(queue, object.id) != &object || lookup(queue, 0x1300ffff)) return 7;
    const auto bind = reinterpret_cast<Bind>(ani + 0x5970);
    for (Num scenario : {0u, 1u, 2u}) {
        Mesh mesh{};
        Key key{object.id, 2, 0, 0, 0};
        mesh[0x204 / 4] = 0xbad;
        mesh[0x208 / 4] = 0xace;
        object.iid0d_result = scenario == 0 ? 0x1357000d : 0;
        object.write = scenario == 0;
        resource.invalidate_key = scenario == 2;
        next = 0;
        calls.fill(0);
        const Num result = bind(&mesh, &key);
        const Num expected = scenario == 0 ? reinterpret_cast<Num>(&object) : 0xbad;
        if (mesh[0x204 / 4] != expected || mesh[0x208 / 4] != 0x11223344 ||
            result != object.iid0d_result || next != (scenario == 2 ? 5u : 6u)) return 8;
        std::printf("scenario=%u eax=%08x updated_binding=%u world_derived=%08x key0=%08x calls=",
                    scenario, result, unsigned(mesh[0x204 / 4] != 0xbad), mesh[0x208 / 4], key[0]);
        for (unsigned i = 0; i < next; ++i) std::printf("%s%02x", i ? "," : "", calls[i]);
        std::printf("\n");
    }
    return 0;
}

}

int wmain(int argc, wchar_t** argv) {
    if (argc == 3 && std::wcscmp(argv[2], L"--binding") == 0) return binding_probe::run(argv[1]);
    if (argc != 2) return 2;
    const auto image = reinterpret_cast<BYTE*>(load_gog_animesh_image(argv[1]));
    const auto ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!image || !ngi) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    Request input{};
    size_t bytes;
    while ((bytes = std::fread(&input, 1, sizeof(input), stdin)) == sizeof(input)) {
        Response output{};
        if (!run(image, ngi, input, output)) return 5;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 6;
    }
    return bytes == 0 && std::feof(stdin) ? 0 : 7;
}
