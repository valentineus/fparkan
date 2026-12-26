// Control.dll 0x22b00 with a scene whose kind getter is AniMesh.dll 0x2fd0.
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
using KindQuery = Word (__fastcall *)(BYTE*);

struct Request {
    Word kind;
    std::array<Word, 3> device_words;
};

struct Response {
    std::array<Word, 3> device_words;
    Word calls, returned_kind;
};

struct Scene {
    const Word* vtable;
    Word calls, returned_kind;
    KindQuery query;
    BYTE unused[0x6d8 - 0x10];
    Word kind;
};

static_assert(sizeof(void*) == 4);
static_assert(sizeof(Request) == 16 && sizeof(Response) == 20);
static_assert(offsetof(Scene, kind) == 0x6d8);

template<class T>
void put(BYTE* storage, unsigned offset, const T& value) {
    std::memcpy(storage + offset, &value, sizeof(value));
}

template<class T>
T get(const BYTE* storage, unsigned offset) {
    T value;
    std::memcpy(&value, storage + offset, sizeof(value));
    return value;
}

Word __fastcall query_kind(Scene* scene) {
    ++scene->calls;
    scene->returned_kind = scene->query(reinterpret_cast<BYTE*>(scene));
    return scene->returned_kind;
}

bool compare(BYTE* control, BYTE* mesh, const Request& input, Response& output) {
    alignas(4) std::array<BYTE, 0x9c> device{};
    alignas(4) std::array<BYTE, 0x20> owner{};
    std::array<Word, 0x30 / 4> table{};
    table[0x2c / 4] = reinterpret_cast<Word>(query_kind);
    Scene scene{table.data(), 0, 0, reinterpret_cast<KindQuery>(mesh + 0x2fd0), {}, input.kind};
    put(owner.data(), 0x1c, &scene);
    put(device.data(), 0x3c, owner.data());
    put(device.data(), 0x90, input.device_words);

    using Call = void (__fastcall *)(BYTE*);
    const auto before = device;
    reinterpret_cast<Call>(control + 0x217e0)(device.data());
    if (device != before) return false;
    reinterpret_cast<Call>(control + 0x22b00)(device.data());
    output.device_words = get<std::array<Word, 3>>(device.data(), 0x90);
    output.calls = scene.calls;
    output.returned_kind = scene.returned_kind;
    return scene.kind == input.kind && scene.calls == 1;
}

// The tag 9 path uses the real scene handler getter and instrumented effect
// slots. Device pointers are restored to their input bytes after verification.
constexpr size_t device_size = 0x11c;
using DeviceBytes = std::array<BYTE, device_size>;
using Event = std::array<Word, 6>;
using Events = std::array<Event, 12>;
using Fpu = std::array<BYTE, 108>;

struct EffectsRequest {
    Word owner_present, owner_manager;
    DeviceBytes device;
    std::array<Word, 3> resources, handlers;
    Fpu fp;
};

struct EffectsResponse {
    DeviceBytes device;
    Events events;
    Word count;
    Fpu fp;
};

static_assert(sizeof(EffectsRequest) == 424 && sizeof(EffectsResponse) == 684);
static_assert(offsetof(EffectsRequest, fp) == 316 && offsetof(EffectsResponse, fp) == 576);

struct EffectsFixture {
    const EffectsRequest* input;
    BYTE* device;
    Events events{};
    Word count = 0, lookups = 0, scenes = 0;
    bool valid = true;

    void record(Event event) {
        if (count >= events.size()) { valid = false; return; }
        events[count++] = event;
    }
};

struct Manager {
    const Word* vtable;
    EffectsFixture* fixture;
    Word id;
};

struct EffectScene;
using HandlerQuery = Word (__fastcall *)(EffectScene*);
struct EffectScene {
    const Word* vtable;
    EffectsFixture* fixture;
    HandlerQuery query;
    BYTE unused[0x120 - 0x0c];
    Word handler;
};
static_assert(offsetof(EffectScene, handler) == 0x120);

void __stdcall delete_effect(Manager* manager, Word id) {
    manager->fixture->record({1, manager->id, id, 0, 0, 0});
}

Word __stdcall find_effect(Manager* manager, const BYTE* first, const BYTE* second) {
    auto& f = *manager->fixture;
    if (first != f.device + 0xdc || second != f.device + 0xfc || f.lookups >= 3) {
        f.valid = false;
        return 0;
    }
    const Word resource = f.input->resources[f.lookups++];
    f.record({2, manager->id, 0xdc, 0xfc, resource, 0});
    return resource;
}

Word __fastcall query_handler(EffectScene* scene) {
    auto& f = *scene->fixture;
    if (f.scenes >= 3) { f.valid = false; return 0; }
    scene->handler = f.input->handlers[f.scenes++];
    const Word handler = scene->query(scene);
    f.record({3, 0, handler, 0, 0, 0});
    return handler;
}

void __stdcall create_effect(Manager* manager, Word resource, const BYTE* context, Word id) {
    if (!context) { manager->fixture->valid = false; return; }
    manager->fixture->record({4, manager->id, resource, get<Word>(context, 0),
                              get<Word>(context, 4), id});
}

bool compare_effects(BYTE* control, BYTE* mesh, const EffectsRequest& input, EffectsResponse& out) {
    const Word cached = get<Word>(input.device.data(), 0x94);
    if (input.owner_present > 1 || input.owner_manager > 2 || cached > 2 ||
        get<uint16_t>(input.fp.data(), 0) != 0x007f) return false;

    alignas(4) DeviceBytes device = input.device;
    alignas(4) std::array<BYTE, 0x40> owner{};
    std::array<Word, 0x1c / 4> effect_table{};
    effect_table[0x10 / 4] = reinterpret_cast<Word>(find_effect);
    effect_table[0x14 / 4] = reinterpret_cast<Word>(create_effect);
    effect_table[0x18 / 4] = reinterpret_cast<Word>(delete_effect);
    std::array<Word, 0x28 / 4> scene_table{};
    scene_table[0x24 / 4] = reinterpret_cast<Word>(query_handler);
    EffectsFixture fixture{&input, device.data()};
    Manager managers[] = {{effect_table.data(), &fixture, 1}, {effect_table.data(), &fixture, 2}};
    const auto manager = [&](Word id) -> Manager* { return id ? &managers[id - 1] : nullptr; };
    EffectScene scene{scene_table.data(), &fixture, reinterpret_cast<HandlerQuery>(mesh + 0x17d60),
                      {}, 0};
    put(owner.data(), 0x1c, &scene);
    put(owner.data(), 0x3c, manager(input.owner_manager));
    put(device.data(), 0x3c, input.owner_present ? owner.data() : static_cast<BYTE*>(nullptr));
    put(device.data(), 0x94, manager(cached));

    alignas(16) BYTE saved[512];
    const auto* initial_fp = input.fp.data();
    auto* final_fp = out.fp.data();
    __asm { fxsave saved }
    __asm {
        mov eax, initial_fp
        frstor [eax]
    }
    using Call = void (__fastcall *)(BYTE*);
    reinterpret_cast<Call>(control + 0x254e0)(device.data());
    __asm {
        mov eax, final_fp
        fnsave [eax]
    }
    __asm { fxrstor saved }

    if (!fixture.valid ||
        get<BYTE*>(device.data(), 0x3c) != (input.owner_present ? owner.data() : nullptr)) return false;
    const auto* final_manager = get<Manager*>(device.data(), 0x94);
    Word final_id = 0;
    if (final_manager == &managers[0]) final_id = 1;
    else if (final_manager == &managers[1]) final_id = 2;
    else if (final_manager) return false;
    put(device.data(), 0x94, final_id);
    put(device.data(), 0x3c, get<Word>(input.device.data(), 0x3c));
    out.device = device;
    out.events = fixture.events;
    out.count = fixture.count;
    return true;
}

int serve_effects(BYTE* control, BYTE* mesh) {
    for (;;) {
        EffectsRequest input{};
        const size_t bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (!bytes) return std::ferror(stdin) ? 5 : 0;
        if (bytes != sizeof(input)) return 5;
        EffectsResponse output{};
        if (!compare_effects(control, mesh, input, output)) return 6;
        const Word returned = 0;
        if (std::fwrite(&returned, 1, sizeof(returned), stdout) != sizeof(returned) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 7;
    }
}

struct PairRequest {
    DeviceBytes device;
    std::array<std::array<BYTE, 32>, 2> names;
};
struct PairResponse {
    DeviceBytes device;
    Word refreshes;
};
static_assert(sizeof(PairRequest) == 0x15c && sizeof(PairResponse) == 0x120);

BYTE* pair_control;
Word pair_refreshes;
void __fastcall refresh_pair(BYTE* device) {
    ++pair_refreshes;
    using Refresh = void (__fastcall *)(BYTE*);
    reinterpret_cast<Refresh>(pair_control + 0x254e0)(device);
}

bool compare_pair(BYTE* control, const PairRequest& input, PairResponse& out) {
    if (get<Word>(input.device.data(), 0x3c) != 0 ||
        !std::memchr(input.device.data() + 0xdc, 0, 32) ||
        !std::memchr(input.device.data() + 0xfc, 0, 32) ||
        !std::memchr(input.names[0].data(), 0, 32) ||
        !std::memchr(input.names[1].data(), 0, 32)) return false;
    alignas(4) DeviceBytes device = input.device;
    std::array<Word, 2> table{};
    table[1] = reinterpret_cast<Word>(refresh_pair);
    put(device.data(), 0, table.data());
    pair_control = control;
    pair_refreshes = 0;
    using SetPair = void (__fastcall *)(BYTE*, Word, const BYTE*, const BYTE*);
    reinterpret_cast<SetPair>(control + 0x25600)(
        device.data(), 0, input.names[0].data(), input.names[1].data());
    if (get<Word>(device.data(), 0) != reinterpret_cast<Word>(table.data())) return false;
    put(device.data(), 0, get<Word>(input.device.data(), 0));
    out.device = device;
    out.refreshes = pair_refreshes;
    return true;
}

int serve_pair(BYTE* control) {
    for (;;) {
        PairRequest input{};
        const size_t bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (!bytes) return std::ferror(stdin) ? 5 : 0;
        if (bytes != sizeof(input)) return 5;
        PairResponse output{};
        if (!compare_pair(control, input, output)) return 6;
        const Word returned = 0;
        if (std::fwrite(&returned, 1, sizeof(returned), stdout) != sizeof(returned) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 7;
    }
}
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && (argc != 3 || (std::wcscmp(argv[2], L"effects") != 0 &&
                                  std::wcscmp(argv[2], L"pair") != 0))) return 2;
    const HMODULE mesh = load_gog_animesh_image(argv[1]);
    auto* control = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Control.dll"));
    if (!mesh || !control) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    if (argc == 3) {
        if (std::wcscmp(argv[2], L"pair") == 0) return serve_pair(control);
        return serve_effects(control, reinterpret_cast<BYTE*>(mesh));
    }
    for (;;) {
        Request input{};
        const size_t bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (!bytes) return std::ferror(stdin) ? 5 : 0;
        if (bytes != sizeof(input)) return 5;
        Response output{};
        if (!compare(control, reinterpret_cast<BYTE*>(mesh), input, output)) return 6;
        const Word returned = 0;
        if (std::fwrite(&returned, 1, sizeof(returned), stdout) != sizeof(returned) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 7;
    }
}
