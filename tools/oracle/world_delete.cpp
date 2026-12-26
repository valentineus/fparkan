// From an x86 Native Tools command prompt at the repository root:
// if not exist target\oracle\layer1\render-vtable mkdir target\oracle\layer1\render-vtable
// cl /nologo /std:c++20 /EHsc /O2 /W4 /WX /MT /Fotarget/oracle/layer1/render-vtable/world_delete.obj tools/oracle/world_delete.cpp /link /OUT:target/oracle/layer1/render-vtable/world_delete.exe
// PowerShell:
// $dll = 'C:\GOG Games\Parkan - Iron Strategy\World3D.dll'
// .\target\oracle\layer1\render-vtable\world_delete.exe $dll

#include "gog_image.h"
#include <algorithm>
#include <array>
#include <bit>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <initializer_list>

using Word = std::uint32_t;
static_assert(sizeof(void*) == sizeof(Word));

struct Scene {
    const Word* methods;
    Word label;
    Word id;
    Word release_result;
};

enum Call : Word { Id = 1, Parent, Notify, Unregister, Release, NestedReturn, Redirected };
enum class Change { None, Handler, Queue };

struct Event {
    Word call, object, argument;
    bool operator==(const Event&) const = default;
};

static std::array<Event, 12> events;
static std::size_t event_count;
using Delete = Word(__stdcall*)(Word, Word);
static Delete delete_object;
static const Scene* reenter_once;
static Word* queue_state;
static Word* handler_state;
static bool clear_queue_on_notify;
static std::size_t changing_id_calls;

static void require(bool condition, const char* description) {
    if (!condition) {
        std::fprintf(stderr, "failed: %s\n", description);
        std::exit(2);
    }
}

static void log(Call call, Word object, Word argument = 0) {
    require(event_count < events.size(), "fixture call bound");
    events[event_count++] = {call, object, argument};
}

static void __cdecl redirected_notify(Word id, Word event) { log(Redirected, id, event); }

static Word __fastcall object_id(Scene* scene, Word) {
    Word id = scene->id;
    if (scene->label == 4) {
        const std::array<Word, 3> ids{scene->id, 0x1500001c, 0};
        const auto call = changing_id_calls++;
        require(call < ids.size(), "changing fixture ID call bound");
        id = ids[call];
        if (call == 1) *handler_state = reinterpret_cast<Word>(&redirected_notify);
    }
    log(Id, scene->label, id);
    return id;
}

static Word __stdcall get_parent(Scene* scene) {
    log(Parent, scene->label);
    return 0;
}

static Word __fastcall release_scene(Scene* scene, Word) {
    log(Release, scene->label, scene->release_result);
    return scene->release_result;
}

static void __cdecl notify(Word id, Word event) {
    log(Notify, id, event);
    if (clear_queue_on_notify) *queue_state = 0;
    if (reenter_once) {
        const auto* scene = reenter_once;
        reenter_once = nullptr;
        const auto result = delete_object(reinterpret_cast<Word>(scene), 1);
        log(NestedReturn, scene->label, result);
    }
}

static Word __stdcall unregister_scene(const Word*, Scene* scene) {
    log(Unregister, scene->label, 0x4455);
    return 0x4455;
}

static Word* state(HMODULE image, Word offset, std::size_t bytes) {
    const auto address = reinterpret_cast<std::uintptr_t>(image) + offset;
    MEMORY_BASIC_INFORMATION memory{};
    require(VirtualQuery(reinterpret_cast<void*>(address), &memory, sizeof(memory)) != 0,
            "state address exists");
    const auto region = reinterpret_cast<std::uintptr_t>(memory.BaseAddress);
    require(memory.AllocationBase == image && memory.State == MEM_COMMIT &&
                (memory.Protect == PAGE_READWRITE || memory.Protect == PAGE_WRITECOPY) &&
                bytes <= memory.RegionSize - (address - region),
            "state belongs to writable mapped image data");
    return reinterpret_cast<Word*>(address);
}

static Word address(const Scene& scene) { return reinterpret_cast<Word>(&scene); }

int wmain(int argc, wchar_t** argv) {
    require(argc == 2, "expected a World3D.dll path");
    const HMODULE image = map_gog_image(argv[1], 208896, {
        0x17, 0xe4, 0xa3, 0x08, 0x9b, 0x25, 0x83, 0xa8,
        0xcf, 0x23, 0x56, 0xc9, 0xdb, 0x03, 0x90, 0xb1,
        0xab, 0xa1, 0x38, 0x35, 0x6a, 0x09, 0x13, 0x0d,
        0x79, 0xb4, 0xe7, 0xe4, 0x79, 0x1d, 0xa6, 0x1e,
    });
    require(image != nullptr, "load isolated World3D image with known GOG SHA-256");
    const auto symbol = GetProcAddress(image, "DeleteGameObject");
    require(symbol && reinterpret_cast<std::uintptr_t>(symbol) ==
                          reinterpret_cast<std::uintptr_t>(image) + 0x87e0,
            "DeleteGameObject export is World3D RVA 0x87e0");
    delete_object = std::bit_cast<Delete>(symbol);

    std::array<Word, 10> methods{};
    methods[0x4 / 4] = reinterpret_cast<Word>(&release_scene);
    methods[0xc / 4] = reinterpret_cast<Word>(&get_parent);
    methods[0x24 / 4] = reinterpret_cast<Word>(&object_id);
    std::array<Word, 4> queue_methods{};
    queue_methods[0xc / 4] = reinterpret_cast<Word>(&unregister_scene);
    const Word queue_object = reinterpret_cast<Word>(queue_methods.data());

    const Scene first{methods.data(), 1, 0, 0x1111};
    const Scene second{methods.data(), 2, 0, 0x5a22};
    const Scene registered_scene{methods.data(), 3, 0x1500000c, 0x6733};
    const Scene changing_scene{methods.data(), 4, 0x1500000c, 0x7844};

    auto& count = *state(image, 0x7951e0, sizeof(Word));
    auto& delay = *state(image, 0x7951b0, sizeof(Word));
    auto& handler = *state(image, 0x13b59c, sizeof(Word));
    auto& queue = *state(image, 0x79516c, sizeof(Word));
    handler_state = &handler;
    queue_state = &queue;
    constexpr std::size_t snapshot_words = 48;
    Word* const pending = state(image, 0x1525c8, snapshot_words * sizeof(Word));

    const auto run = [&](const char* name, const Scene& scene, Word flag, Word expected_result,
                         Word expected_count, std::array<Word, 4> expected_slots,
                         std::initializer_list<Event> expected_events, Change change = Change::None) {
        event_count = 0;
        std::array<Word, snapshot_words> expected_snapshot;
        std::copy_n(pending, snapshot_words, expected_snapshot.begin());
        std::copy(expected_slots.begin(), expected_slots.end(), expected_snapshot.begin());
        const auto old_delay = delay;
        const auto old_handler = handler;
        const auto old_queue = queue;
        const auto old_count = count;
        const Word result = delete_object(address(scene), flag);
        const auto label = [&](Word slot) {
            if (slot == address(first)) return first.label;
            if (slot == address(second)) return second.label;
            return slot;
        };
        std::printf("%s scene=%x flag=%x delay=%x queue=%x count=%x->%x slots=%x,%x,%x,%x eax=%x calls=",
                    name, scene.label, flag, old_delay, old_queue != 0 ? 1u : 0u,
                    old_count, count, label(pending[0]), label(pending[1]), pending[2], pending[3], result);
        for (std::size_t index = 0; index < event_count; ++index) {
            const auto& event = events[index];
            std::printf("%x:%x:%x%s", event.call, event.object, event.argument,
                        index + 1 == event_count ? "" : ",");
        }
        std::puts("");
        require(result == expected_result && count == expected_count, name);
        const Word expected_handler =
            change == Change::Handler ? reinterpret_cast<Word>(&redirected_notify) : old_handler;
        require(delay == old_delay && handler == expected_handler &&
                    queue == (change == Change::Queue ? 0 : old_queue), "other DLL globals");
        require(std::equal(expected_snapshot.begin(), expected_snapshot.end(), pending), "pending snapshot");
        require(event_count == expected_events.size(), "event count");
        std::size_t index = 0;
        for (const auto& event : expected_events) {
            require(events[index++] == event, "event sequence");
        }
    };

    count = 0;
    delay = 1;
    handler = reinterpret_cast<Word>(&notify);
    const Word queue_address = reinterpret_cast<Word>(&queue_object);
    queue = queue_address;
    pending[0] = pending[1] = 0;
    pending[2] = 0x31415926;
    pending[3] = 0x27182818;
    const std::array<Word, 4> one{address(first), 0, pending[2], pending[3]};
    const std::array<Word, 4> two{address(first), address(second), pending[2], pending[3]};
    run("append-first", first, 0, 1, 1, one, {});
    run("append-second", second, 0, 1, 2, two, {});
    run("duplicate-second", second, 0, 1, 2, two, {});
    run("force-cancel-second", second, 2, second.release_result, 2, one,
        {{Id, 2, 0}, {Parent, 2, 0}, {Id, 2, 0}, {Release, 2, second.release_result}});

    delay = 0;
    queue = 0;
    run("registered-no-queue", registered_scene, 0, 0, 2, one,
        {{Id, 3, registered_scene.id}, {Id, 3, registered_scene.id},
         {Notify, registered_scene.id, 2}, {Parent, 3, 0}, {Id, 3, registered_scene.id}});
    queue = queue_address;
    run("registered-with-queue", registered_scene, 0, registered_scene.release_result, 2, one,
        {{Id, 3, registered_scene.id}, {Id, 3, registered_scene.id},
         {Notify, registered_scene.id, 2}, {Parent, 3, 0}, {Id, 3, registered_scene.id},
         {Unregister, 3, 0x4455}, {Release, 3, registered_scene.release_result}});
    reenter_once = &first;
    const std::array<Word, 4> empty{0, 0, pending[2], pending[3]};
    run("registered-reentry", registered_scene, 0, registered_scene.release_result, 2,
        empty,
        {{Id, 3, registered_scene.id}, {Id, 3, registered_scene.id},
         {Notify, registered_scene.id, 2}, {Id, 1, 0}, {Parent, 1, 0}, {Id, 1, 0},
         {Release, 1, first.release_result}, {NestedReturn, 1, first.release_result},
         {Parent, 3, 0}, {Id, 3, registered_scene.id}, {Unregister, 3, 0x4455},
         {Release, 3, registered_scene.release_result}});
    handler = 0;
    run("registered-no-handler", registered_scene, 0, registered_scene.release_result, 2, empty,
        {{Id, 3, registered_scene.id}, {Parent, 3, 0}, {Id, 3, registered_scene.id},
         {Unregister, 3, 0x4455}, {Release, 3, registered_scene.release_result}});
    handler = reinterpret_cast<Word>(&notify);
    run("id-and-handler-change", changing_scene, 1, changing_scene.release_result, 2, empty,
        {{Id, 4, changing_scene.id}, {Id, 4, 0x1500001c}, {Redirected, 0x1500001c, 2},
         {Parent, 4, 0}, {Id, 4, 0}, {Release, 4, changing_scene.release_result}}, Change::Handler);
    handler = reinterpret_cast<Word>(&notify);
    clear_queue_on_notify = true;
    run("queue-cleared-by-hook", registered_scene, 1, 0, 2, empty,
        {{Id, 3, registered_scene.id}, {Id, 3, registered_scene.id},
         {Notify, registered_scene.id, 2}, {Parent, 3, 0}, {Id, 3, registered_scene.id}}, Change::Queue);

    count = 0;
    delay = 0x80000001;
    run("raw-delay-first", first, 0, 0x80000001, 1, one, {});
    run("duplicate-zero-index", first, 0, 0, 1, one, {});
    std::puts("OK 12");
}
