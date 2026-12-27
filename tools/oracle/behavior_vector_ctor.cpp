// Behavior.dll +0x20660. Only the allocator is replaced with a recording
#include "behavior_constructor_oracle.h"

alignas(16) static BYTE object[48];

__declspec(noinline) static Word invoke() {
    Word result = 0xffffffff;
    __try {
        using Constructor = void* (__thiscall*)(void*);
        void* value = reinterpret_cast<Constructor>(image + 0x20660)(object);
        check(value == object);
        result = 0x5000;
    } __except (capture(GetExceptionInformation())) {
    }
    return result;
}

static void run(const Word* q) {
    fail_at = q[0];
    check(fail_at <= 4);
    const Word seed = q[1];
    event_count = allocations = 0;
    std::memset(events, 0, sizeof(events));
    std::memset(exception_record, 0, sizeof(exception_record));
    std::memset(exception_object, 0, sizeof(exception_object));
    for (Word i = 0; i < 12; ++i) store(object + i * 4, seed ^ (i * 0x9e3779b9u));
    for (Word i = 0; i < 4; ++i) {
        for (Word j = 0; j < sizeof(blocks[i]); ++j) {
            blocks[i][j] = static_cast<BYTE>(seed + i * 31 + j * 17);
        }
    }
    const Word result = invoke();
    alignas(4) BYTE normalized[48];
    std::memcpy(normalized, object, sizeof(object));
    for (Word off : {0u, 4u, 8u, 0x1cu}) {
        const Word value = load(normalized + off);
        for (Word rva : {0x59698u, 0x598a0u, 0x5968cu, 0x59674u, 0x59618u}) {
            if (value == ptr(image + rva)) store(normalized + off, 0x10000000 + rva);
        }
    }
    for (Word off : {0x14u, 0x28u}) {
        const Word value = load(normalized + off);
        for (Word i = 0; i < 4; ++i) {
            if (value == ptr(blocks[i])) store(normalized + off, 0x7000 + i * 0x1000);
        }
    }
    check(std::fwrite(&result, 4, 1, stdout) == 1);
    check(std::fwrite(normalized, 1, sizeof(normalized), stdout) == sizeof(normalized));
    check(std::fwrite(&event_count, 4, 1, stdout) == 1);
    check(std::fwrite(events, 1, sizeof(events), stdout) == sizeof(events));
    check(std::fwrite(blocks, 1, sizeof(blocks), stdout) == sizeof(blocks));
    check(std::fwrite(exception_record, 1, sizeof(exception_record), stdout) == sizeof(exception_record));
    check(std::fwrite(exception_object, 1, sizeof(exception_object), stdout) == sizeof(exception_object));
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    HMODULE module = initialize_behavior_constructor(argv[1]);
    if (!module) return 3;
    Word request[2];
    while (std::fread(request, 4, 2, stdin) == 2) run(request);
    check(std::feof(stdin) != 0 && std::ferror(stdin) == 0);
    return FreeLibrary(module) ? 0 : 4;
}
