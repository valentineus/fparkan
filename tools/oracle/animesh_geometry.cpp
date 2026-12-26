// AniMesh.dll geometry queries. Standalone 32-bit differential fixture.
#include "gog_animesh.h"
#include <array>
#include <bit>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Byte = unsigned char;
static_assert(sizeof(void*) == 4);

struct Request {
    Word kind, selector, has_slot, scaled;
    std::array<Word, 4> options;
    std::array<Word, 3> scale;
    std::array<Word, 16> matrix;
    std::array<Word, 10> bounds;
    std::array<Word, 24> output;
};
struct Reply {
    Word eax;
    std::array<Word, 24> output;
    std::uint16_t control, status, tags, reserved;
    std::array<std::array<Byte, 10>, 8> st;
};
// Protected-mode x87 save area, used to establish the same empty stack for
// every case. The instruction and data pointers are not part of the reply.
struct FpuImage {
    Word control, status, tags, pointers[4];
    std::array<std::array<Byte, 10>, 8> st;
};
static_assert(sizeof(Request) == 244 && sizeof(Reply) == 188 && sizeof(FpuImage) == 108);

struct NodeRequest {
    Word flags, parent, has_slot;
    std::array<Word, 16> matrix;
    std::array<Word, 10> bounds;
};
struct AggregateRequest {
    Word kind, selector, node, count, scaled;
    std::array<Word, 4> options;
    std::array<Word, 3> scale;
    Word mxcsr;
    std::array<Word, 16> scene_matrix;
    std::array<std::array<Word, 4>, 2> root_sphere;
    std::array<std::array<Word, 24>, 2> root_corners;
    std::array<NodeRequest, 4> nodes;
    std::array<Word, 24> output;
    Word descriptor_output_word, options_output_word;
};
struct AggregateReply {
    Word eax, eax_is_output;
    std::array<Word, 24> output;
    std::uint16_t control, status, tags, reserved;
    std::array<std::array<Byte, 10>, 8> st;
    Word mxcsr;
};
static_assert(sizeof(AggregateRequest) == 908 && sizeof(AggregateReply) == 196);

static void write_word(Byte* bytes, unsigned offset, Word value) {
    std::memcpy(bytes + offset, &value, 4);
}

static void write_matrix(Byte* bytes, unsigned offset, std::array<Word, 16> matrix,
                         Word selector, Word slot) {
    if (selector != slot) {
        const float slot_offset = static_cast<float>(slot);
        const float translation[]{11.0f + slot_offset, -21.0f - slot_offset, 31.0f + slot_offset};
        for (unsigned axis = 0; axis < 3; ++axis) {
            if (axis != slot) {
                for (unsigned column = 0; column < 3; ++column)
                    matrix[4 * axis + column] ^= 0x80000000U;
            }
            Word& current = matrix[3 + 4 * axis];
            const Word value = std::bit_cast<Word>(translation[axis]);
            current = current == value ? value ^ 0x80000000U : value;
        }
    }
    std::memcpy(bytes + offset, matrix.data(), sizeof matrix);
}

static bool run(Byte* image, const Request& request, Reply& reply) {
    if (request.kind > 1 || request.selector > 2 || request.has_slot > 1 ||
        request.scaled > 1 || request.options[3] != 1) return false;
    alignas(16) std::array<Byte, 0x300> mesh{};
    alignas(16) std::array<Byte, 0x130> node{};
    std::array<std::uint16_t, 23> res1{};
    res1[4] = request.has_slot ? 0 : 0xffff;
    std::array<Word, 17> slot{};
    std::memcpy(slot.data() + 2, request.bounds.data(), sizeof(request.bounds));
    std::array<Word, 3> resource{
        reinterpret_cast<Word>(res1.data()), 0, reinterpret_cast<Word>(slot.data())};
    write_word(node.data(), 8, 0);
    write_word(node.data(), 0x12c, reinterpret_cast<Word>(resource.data()));
    write_matrix(node.data(), 0x20, request.matrix, request.selector, 2);
    write_matrix(node.data(), 0x60, request.matrix, request.selector, 0);
    write_word(mesh.data(), 0, reinterpret_cast<Word>(image + 0x2057c));
    write_word(mesh.data(), 0x1a8, reinterpret_cast<Word>(node.data()));
    write_word(mesh.data(), 0x1ac, 1);
    mesh[0x154] = static_cast<Byte>(request.scaled);
    std::memcpy(mesh.data() + 0x158, request.scale.data(), sizeof(request.scale));
    Word descriptor[]{0, 0};
    struct Guarded {
        Word before;
        std::array<Word, 24> output;
        Word after;
    } guarded{0x6c6c6c6c, request.output, 0x93939393};
    using Query = Word(__fastcall*)(void*, const Word*, Word, Word*, const Word*);
    const auto query = reinterpret_cast<Query>(image + (request.kind ? 0xf760 : 0xf3b0));
    FpuImage initial{};
    initial.control = 0x007f;
    initial.tags = 0xffff;
    FpuImage final{};
    __asm { frstor initial }
    const Word eax = query(mesh.data() + 8, descriptor, request.selector,
                           guarded.output.data(), request.options.data());
    __asm { fnsave final }
    if (guarded.before != 0x6c6c6c6c || guarded.after != 0x93939393) return false;
    reply.eax = request.kind ? 0 : eax;
    reply.output = guarded.output;
    reply.control = static_cast<std::uint16_t>(final.control);
    reply.status = static_cast<std::uint16_t>(final.status);
    reply.tags = static_cast<std::uint16_t>(final.tags);
    reply.reserved = 0;
    reply.st = final.st;
    return true;
}

static bool aggregate(Byte* image, const AggregateRequest& request, AggregateReply& reply) {
    if (request.kind > 1 || request.selector > 2 || request.count == 0 ||
        request.count > 4 || request.node >= request.count || request.scaled > 1 ||
        (request.mxcsr & ~0xffbfU) || (request.mxcsr & 0x1f80U) != 0x1f80U) return false;
    const Word descriptor_word = request.descriptor_output_word;
    const Word options_word = request.options_output_word;
    if (descriptor_word > 23 || options_word > 21 ||
        (!request.kind && (descriptor_word || options_word))) return false;
    if (descriptor_word) {
        const Word initial_node = request.output[descriptor_word];
        if (initial_node >= request.count || request.nodes[initial_node].has_slot) return false;
        // After publishing a missing-slot box, the aliased node must be zero.
        const Word axis = descriptor_word % 3;
        if (request.selector != 1 && request.nodes[initial_node].matrix[3 + 4 * axis]) return false;
    }
    alignas(16) std::array<Byte, 0x300> mesh{};
    alignas(16) std::array<Byte, 0x800> scene{};
    alignas(16) std::array<std::array<Byte, 0x130>, 4> nodes{};
    std::array<std::array<std::uint16_t, 23>, 4> res1{};
    std::array<std::array<Word, 17>, 4> slots{};
    std::array<std::array<Word, 3>, 4> resources{};
    for (unsigned i = 0; i < request.count; ++i) {
        const auto& input = request.nodes[i];
        if (input.flags > 0xffff || input.has_slot > 1 ||
            (input.parent != 0xffffffff && input.parent >= i)) return false;
        res1[i][0] = static_cast<std::uint16_t>(input.flags);
        res1[i][4] = input.has_slot ? 0 : 0xffff;
        std::memcpy(slots[i].data() + 2, input.bounds.data(), sizeof(input.bounds));
        resources[i] = {reinterpret_cast<Word>(res1[i].data()), 0,
                        reinterpret_cast<Word>(slots[i].data())};
        write_matrix(nodes[i].data(), 0x20, input.matrix, request.selector, 2);
        write_matrix(nodes[i].data(), 0x60, input.matrix, request.selector, 0);
        write_word(nodes[i].data(), 0x18, input.parent);
        write_word(nodes[i].data(), 0x12c, reinterpret_cast<Word>(resources[i].data()));
    }
    write_word(mesh.data(), 0, reinterpret_cast<Word>(image + 0x2057c));
    write_word(mesh.data(), 8, reinterpret_cast<Word>(image + 0x2050c));
    write_word(mesh.data(), 0x1c, reinterpret_cast<Word>(scene.data()));
    write_word(mesh.data(), 0x1a8, reinterpret_cast<Word>(nodes.data()));
    write_word(mesh.data(), 0x1ac, request.count);
    mesh[0x154] = static_cast<Byte>(request.scaled);
    std::memcpy(mesh.data() + 0x158, request.scale.data(), sizeof(request.scale));
    std::memcpy(mesh.data() + 0x114, request.root_sphere[0].data(), 16);
    std::memcpy(mesh.data() + 0x124, request.root_sphere[1].data(), 16);
    std::memcpy(mesh.data() + 0x54, request.root_corners[0].data(), 96);
    std::memcpy(mesh.data() + 0xb4, request.root_corners[1].data(), 96);
    write_word(scene.data(), 0, reinterpret_cast<Word>(image + 0x201d4));
    write_word(scene.data(), 0x0c, 0xffffffff);
    write_word(scene.data(), 0x7b8, 0x10101);
    constexpr unsigned scene_offsets[]{0x738, 0x6f8, 0x778};
    for (Word slot = 0; slot < 3; ++slot)
        write_matrix(scene.data(), scene_offsets[slot], request.scene_matrix, request.selector, slot);
    Word descriptor[]{0, request.node};
    struct Guarded {
        Word before;
        std::array<Word, 24> output;
        Word after;
    } guarded{0x6c6c6c6c, request.output, 0x93939393};
    using Query = Word(__fastcall*)(void*, const Word*, Word, Word*, const Word*);
    const auto query = reinterpret_cast<Query>(image + (request.kind ? 0xf760 : 0xf3b0));
    FpuImage initial{};
    initial.control = 0x007f;
    initial.tags = 0xffff;
    FpuImage final{};
    Word old_mxcsr, final_mxcsr;
    const Word new_mxcsr = request.mxcsr;
    __asm { stmxcsr old_mxcsr }
    __asm { ldmxcsr new_mxcsr }
    __asm { frstor initial }
    const Word eax = query(mesh.data() + 8,
                           descriptor_word ? guarded.output.data() + descriptor_word - 1 : descriptor,
                           request.selector, guarded.output.data(),
                           options_word ? guarded.output.data() + options_word - 1 : request.options.data());
    __asm { fnsave final }
    __asm { stmxcsr final_mxcsr }
    __asm { ldmxcsr old_mxcsr }
    if (guarded.before != 0x6c6c6c6c || guarded.after != 0x93939393) return false;
    reply.eax_is_output = !request.kind && eax == reinterpret_cast<Word>(guarded.output.data());
    reply.eax = request.kind || reply.eax_is_output ? 0 : eax;
    reply.output = guarded.output;
    reply.control = static_cast<std::uint16_t>(final.control);
    reply.status = static_cast<std::uint16_t>(final.status);
    reply.tags = static_cast<std::uint16_t>(final.tags);
    reply.reserved = 0;
    reply.st = final.st;
    reply.mxcsr = final_mxcsr;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && argc != 3) return 1;
    auto* image = reinterpret_cast<Byte*>(load_gog_animesh_image(argv[1]));
    if (!image) return 2;
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
    if (argc == 3) {
        if (std::wcscmp(argv[2], L"--aggregate") != 0) return 6;
        AggregateRequest request{};
        while (true) {
            const auto count = std::fread(&request, 1, sizeof(request), stdin);
            if (count == 0 && std::feof(stdin)) return 0;
            if (count != sizeof(request)) return 3;
            AggregateReply reply{};
            if (!aggregate(image, request, reply)) return 4;
            if (std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) return 5;
        }
    }
    Request request{};
    while (true) {
        const auto count = std::fread(&request, 1, sizeof(request), stdin);
        if (count == 0 && std::feof(stdin)) return 0;
        if (count != sizeof(request)) return 3;
        Reply reply{};
        if (!run(image, request, reply)) return 4;
        if (std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) return 5;
    }
}
