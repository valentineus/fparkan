// Control.dll collision QueryInterface, target store and +e980/0x7f.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
constexpr Word ObjectToken = 0x10000000;
using Object = std::array<Word, 0x68 / 4>;
using Owner = std::array<Word, 0x668 / 4>;
struct Request { Word mode, iid, value, initial, alias, notify, seed; };
struct Response {
    Word eax, out, target, fp_unchanged;
    Object object_delta;
    Owner owner_delta;
};
static_assert(sizeof(void*) == 4 && sizeof(Request) == 28);
static_assert(sizeof(Response) == (4 + 0x68 / 4 + 0x668 / 4) * 4);

static Word ptr(const void* value) { return reinterpret_cast<Word>(value); }
static Word slot(Word object, Word offset) {
    return *reinterpret_cast<Word*>(*reinterpret_cast<Word*>(object) + offset);
}
static bool same_fp(const BYTE* a, const BYTE* b) {
    if (std::memcmp(a, b, 5) || std::memcmp(a + 24, b + 24, 4)) return false;
    for (size_t i = 0; i < 8; ++i)
        if (std::memcmp(a + 32 + i * 16, b + 32 + i * 16, 10)) return false;
    return true;
}

static bool run(BYTE* control, const Request& request, Response& response) {
    if (request.mode > 2 || request.alias > 3 || request.notify > 1) return false;
    alignas(4) Object object;
    std::memset(object.data(), 0xa5, sizeof(object));
    using Construct = BYTE* (__thiscall *)(BYTE*, Word, Word);
    using Destroy = void (__fastcall *)(BYTE*);
    auto* raw = reinterpret_cast<BYTE*>(object.data());
    if (reinterpret_cast<Construct>(control + 0x1f290)(raw, 0, 0) != raw ||
        object[0] != ptr(control + 0x3c2fc) || object[1] != ptr(control + 0x3c2f4) ||
        slot(ptr(raw + 4), 0) != ptr(control + 0x1f4e0) ||
        slot(ptr(raw), 0x18) != ptr(control + 0x1fe20)) return false;
    Owner owner;
    for (size_t i = 0; i < owner.size(); ++i)
        owner[i] = request.seed + static_cast<Word>(i) * 0x9e3779b9;
    Word receiver = 0;
    if (request.notify) {
        if (request.mode == 2) {
            using Query = Word (__fastcall *)(BYTE*, Word, Word*);
            if (!reinterpret_cast<Query>(slot(ptr(raw + 4), 0))(raw + 4, 0x28, &receiver) ||
                receiver != ptr(raw)) return false;
        } else {
            receiver = ptr(raw);
        }
    }
    owner[0x34 / 4] = receiver;
    object[0x28 / 4] = request.initial;
    Word external = request.value;
    Word* argument = &external;
    if (request.alias == 1) argument = &owner[0x54c / 4];
    if (request.alias == 2) argument = &object[0x28 / 4];
    if (request.alias == 3) argument = &owner[0x5b0 / 4];
    *argument = request.value;
    const Object before_object = object;
    const Owner before_owner = owner;
    Word out = request.seed, result = 0;
    alignas(16) BYTE before_fp[512]{}, after_fp[512]{};
    __asm fxsave before_fp
    if (request.mode == 0) {
        using Query = Word (__fastcall *)(BYTE*, Word, Word*);
        result = reinterpret_cast<Query>(slot(ptr(raw + 4), 0))(raw + 4, request.iid, &out);
        if (result && out == ptr(raw)) out = ObjectToken;
    } else if (request.mode == 1) {
        const Word self = ptr(raw), value = request.value, seed = request.seed;
        const Word entry = slot(self, 0x18);
        __asm {
            mov ecx, self
            mov edx, value
            mov eax, seed
            call entry
            mov result, eax
        }
    } else {
        const Word self = ptr(owner.data()), entry = ptr(control + 0xe980);
        __asm {
            push argument
            push 0x7f
            push self
            call entry
            mov result, eax
        }
    }
    __asm fxsave after_fp
    response.eax = result;
    response.out = out;
    response.target = object[0x28 / 4];
    response.fp_unchanged = same_fp(before_fp, after_fp);
    for (size_t i = 0; i < object.size(); ++i)
        response.object_delta[i] = before_object[i] ^ object[i];
    for (size_t i = 0; i < owner.size(); ++i)
        response.owner_delta[i] = before_owner[i] ^ owner[i];
    reinterpret_cast<Destroy>(control + 0x1f470)(raw);
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || !load_gog_animesh_image(argv[1])) return 2;
    auto* control = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Control.dll"));
    if (!control) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Request request{};
        const size_t bytes = std::fread(&request, 1, sizeof(request), stdin);
        if (!bytes) return std::ferror(stdin) ? 5 : 0;
        if (bytes != sizeof(request)) return 5;
        Response response{};
        if (!run(control, request, response)) return 6;
        if (std::fwrite(&response, 1, sizeof(response), stdout) != sizeof(response)) return 7;
    }
}
