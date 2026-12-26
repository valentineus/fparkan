#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Vec = std::array<Word, 3>;
using Matrix = std::array<Word, 16>;
static_assert(sizeof(void*) == 4, "This fixture calls the x86 DLL");

template<typename T>
static void put(BYTE* base, unsigned offset, const T& value) {
    std::memcpy(base + offset, &value, sizeof(T));
}

template<typename T>
static T take(const BYTE* base, unsigned offset) {
    T value;
    std::memcpy(&value, base + offset, sizeof(T));
    return value;
}

struct Object { Word* table; };
struct Call { Word kind; uint16_t status; uint16_t reserved; };
struct Input {
    const char* name;
    Vec requested;
    Vec backup;
    Word time;
    Word gate_a, gate_b;
    Word accumulator, rate;
    bool occupied = false;
};

struct Request {
    Vec requested, fallback, saved;
    Matrix prior, current, published;
    Word time, gate_a, gate_b, accumulator, rate;
    uint16_t initial_status, occupied;
};

struct Response {
    Word accumulator;
    Vec saved;
    Matrix prior, current, published, submitted;
    uint16_t control, status, tags, reserved;
    std::array<BYTE, 80> registers;
    Word count;
    std::array<Call, 2> calls;
};
static_assert(sizeof(Request) == 252);
static_assert(sizeof(Response) == 380);

static std::array<BYTE, 0x3a0> owner;
static std::array<Word, 5> provider_table;
static std::array<Word, 8> scene_table;
static Object provider{provider_table.data()};
static Object scene{scene_table.data()};
static const Input* input;
static std::array<Call, 2> calls;
static unsigned count;
static Matrix published;
static bool valid;

static void record(Word kind) {
    uint16_t status;
    __asm fnstsw status
    if (count == calls.size()) { valid = false; return; }
    calls[count++] = {kind, status, 0};
}

static void __stdcall query_rate(Object* self, const Word** output) {
    if (self != &provider || output == nullptr) { valid = false; return; }
    record(1);
    *output = &input->rate;
}

static void __stdcall publish(Object* self, Word selector, const Matrix* matrix) {
    if (self != &scene || selector != 2 || matrix == nullptr ||
        reinterpret_cast<const BYTE*>(matrix) != owner.data() + 0x2e4) {
        valid = false;
        return;
    }
    record(2);
    published = *matrix;
}

static void print_vec(const Vec& vector) {
    std::printf("%08x,%08x,%08x", vector[0], vector[1], vector[2]);
}

static bool run(BYTE* image, const Input& test, const Request* request, Response& response) {
    constexpr Vec normal{0, 0, 0x3f800000};
    if (take<Vec>(image, 0x43b40) != normal) return false;
    owner.fill(0xa5);
    calls.fill({});
    count = 0;
    published.fill(0);
    input = &test;
    valid = true;
    put(owner.data(), 0x1c, &scene);
    put(owner.data(), 0x44, &provider);
    put(owner.data(), 0x1b8, owner.data());
    put(owner.data(), 0x260, test.accumulator);
    put(owner.data(), 0x348, Vec{0x80000000, 0x3f000000, 0xbf800000});
    for (unsigned i = 0; i < 3; ++i) {
        Matrix initial{0x3f800000, 0, 0, 0x80000000, 0, 0x3f800000, 0, 0,
                       0, 0, 0x3f800000, 0x3f800000 + 0x00800000 * i, 0, 0, 0, 0x3f800000};
        put(owner.data(), 0x264 + 0x40 * i, initial);
    }
    if (request) {
        put(owner.data(), 0x348, request->saved);
        put(owner.data(), 0x264, request->current);
        put(owner.data(), 0x2a4, request->prior);
        put(owner.data(), 0x2e4, request->published);
    }
    const auto original = owner;
    alignas(16) BYTE host[512];
    const uint16_t control = 0x007f;
    BYTE env[108];
    __asm {
        fxsave host
        fninit
        fldcw control
        fnsave env
    }
    for (unsigned i = 0; i < 8; ++i) {
        const BYTE element[10]{static_cast<BYTE>(i + 1), 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f};
        std::memcpy(env + 28 + i * 10, element, sizeof(element));
    }
    __asm frstor env
    if (test.occupied) {
        __asm {
            fld1
            fldz
        }
    }
    if (request) {
        __asm fnsave env
        const auto status = static_cast<uint16_t>(
            (take<uint16_t>(env, 4) & 0x3800) | (request->initial_status & 0x473f));
        put(env, 4, status);
        __asm frstor env
    }
    using Correction = void (__thiscall*)(BYTE*, const Vec*, const Vec*, Word, Word, Word);
    reinterpret_cast<Correction>(image + 0x15d60)(
        owner.data() + 0x1b4, &test.requested, &test.backup, test.time, test.gate_a, test.gate_b);
    __asm {
        fnsave env
        fxrstor host
    }
    auto unmodified = owner;
    for (unsigned i = 0; i < 3; ++i) {
        for (unsigned j : {0x0cu, 0x1cu, 0x2cu}) {
            const unsigned field = 0x264 + 0x40 * i + j;
            put(unmodified.data(), field, take<Word>(original.data(), field));
        }
    }
    put(unmodified.data(), 0x260, test.accumulator);
    put(unmodified.data(), 0x348, take<Vec>(original.data(), 0x348));
    if (!valid || count < 1 || calls[count - 1].kind != 2 || unmodified != original ||
        published != take<Matrix>(owner.data(), 0x2e4) || take<Vec>(image, 0x43b40) != normal) return false;
    if (test.occupied) {
        const std::array<BYTE, 20> registers{
            0,0,0,0,0,0,0,0,0,0, 0,0,0,0,0,0,0,0x80,0xff,0x3f,
        };
        if (std::memcmp(env + 28, registers.data(), registers.size()) != 0) return false;
    }
    response.accumulator = take<Word>(owner.data(), 0x260);
    response.saved = take<Vec>(owner.data(), 0x348);
    response.prior = take<Matrix>(owner.data(), 0x2a4);
    response.current = take<Matrix>(owner.data(), 0x264);
    response.published = take<Matrix>(owner.data(), 0x2e4);
    response.submitted = published;
    response.control = take<uint16_t>(env, 0);
    response.status = take<uint16_t>(env, 4);
    response.tags = take<uint16_t>(env, 8);
    response.reserved = 0;
    std::memcpy(response.registers.data(), env + 28, response.registers.size());
    response.count = count;
    response.calls = calls;
    return true;
}

static void print_result(const Input& test, const Response& response) {
    std::printf("%s\t%08x\t", test.name, response.accumulator);
    print_vec(response.saved);
    for (const Matrix& matrix : {response.current, response.prior, response.published}) {
        std::putchar('\t');
        print_vec({matrix[3], matrix[7], matrix[11]});
    }
    std::printf("\t%04x\t%04x", response.status, response.tags);
    for (unsigned i = 0; i < response.count; ++i) {
        std::printf("\t%u,%04x", response.calls[i].kind, response.calls[i].status);
    }
    std::puts("");
}

static int stream(BYTE* image) {
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Request request{};
        const size_t read = std::fread(&request, 1, sizeof(request), stdin);
        if (!read && std::feof(stdin)) return 0;
        if (read != sizeof(request) || request.occupied > 1 || (request.initial_status & ~0x473f)) return 5;
        const Input test{
            "packet", request.requested, request.fallback, request.time, request.gate_a, request.gate_b,
            request.accumulator, request.rate, request.occupied != 0,
        };
        Response response{};
        if (!run(image, test, &request, response)) return 6;
        if (std::fwrite(&response, 1, sizeof(response), stdout) != sizeof(response)) return 7;
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && (argc != 3 || std::wcscmp(argv[2], L"--stdio") != 0)) return 1;
    const auto dll = std::filesystem::path(argv[1]) / L"Control.dll";
    BYTE* image = reinterpret_cast<BYTE*>(load_gog_camera_image(dll.c_str(), GogCameraImage::control));
    if (!image) return 2;
    provider_table[4] = reinterpret_cast<Word>(&query_rate);
    scene_table[7] = reinterpret_cast<Word>(&publish);
    if (argc == 3) return stream(image);
    const Vec request{0x3e800000, 0xbf000000, 0x3f000000};
    const Vec backup{0xbf800000, 0x00000000, 0x80000000};
    const Word half = 0x3f000000, two = 0x40000000;
    const std::array<Input, 8> cases{{
        {"gate-a-cleared", request, backup, half, 0x100, 1, two, two},
        {"gate-b-cleared", request, backup, half, 1, 0x100, two, two},
        {"candidate-greater", request, backup, half, 1, 1, two, two},
        {"candidate-equal", {request[0], request[1], 0x3f400000}, backup, half, 1, 1, two, two},
        {"candidate-smaller", {request[0], request[1], 0x3f800000}, backup, half, 1, 1, two, two},
        {"unordered-delta", {request[0], request[1], 0x7fc12345}, backup, half, 1, 1, two, two},
        {"unordered-rate", request, backup, half, 1, 1, two, 0x7f812345},
        {"occupied", request, backup, half, 1, 1, two, two, true},
    }};
    for (const auto& test : cases) {
        Response response{};
        if (!run(image, test, nullptr, response)) return 3;
        print_result(test, response);
    }
}
