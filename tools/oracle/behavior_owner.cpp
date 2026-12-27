// Behavior.dll +0x36290, including the live +0x20660 constructor and unwind.
#include "behavior_constructor_oracle.h"

alignas(16) static BYTE object[0x180];

__declspec(noinline) static Word invoke(Word owner) {
    Word result = 0xffffffff;
    __try {
        using Constructor = void* (__thiscall*)(void*, Word);
        void* value = reinterpret_cast<Constructor>(image + 0x36290)(object, owner);
        check(value == object);
        result = 0x5000;
    } __except (capture(GetExceptionInformation())) {
    }
    return result;
}

static void run(const Word* q) {
    fail_at = q[0];
    check(fail_at <= 4);
    event_count = allocations = 0;
    std::memset(events, 0, sizeof(events));
    std::memset(exception_record, 0, sizeof(exception_record));
    std::memset(exception_object, 0, sizeof(exception_object));
    for (Word i = 0; i < sizeof(object) / 4; ++i) store(object + i * 4, q[1] ^ (i * 0x9e3779b9u));
    for (Word i = 0; i < 4; ++i) {
        for (Word j = 0; j < sizeof(blocks[i]); ++j) {
            blocks[i][j] = static_cast<BYTE>(q[1] + i * 31 + j * 17);
        }
    }
    std::memcpy(image + 0x66f2c, q + 3, 20);
    const Word result = invoke(q[2]);
    alignas(4) BYTE normalized[sizeof(object)];
    std::memcpy(normalized, object, sizeof(object));
    for (Word off : {0u, 0xe8u, 0xfcu, 0x110u, 0x128u, 0x12cu, 0x130u, 0x144u}) {
        const Word value = load(normalized + off);
        for (Word rva : {0x59568u, 0x59538u, 0x59550u, 0x59f94u, 0x59698u,
                         0x598a0u, 0x5968cu, 0x59674u, 0x59618u}) {
            if (value == ptr(image + rva)) store(normalized + off, 0x10000000 + rva);
        }
    }
    for (Word off : {0x13cu, 0x150u}) {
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
    Word request[8];
    while (std::fread(request, 4, 8, stdin) == 8) run(request);
    check(std::feof(stdin) != 0 && std::ferror(stdin) == 0);
    return FreeLibrary(module) ? 0 : 4;
}
