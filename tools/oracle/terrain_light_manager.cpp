#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <xmmintrin.h>

// GOG Terrain.dll LightManager. All pointers printed below are normalized only
// for the explicitly named fixture objects. The loaded DLLs remain untouched.
using Word = std::uint32_t;
using Create = Word* (__stdcall*)(Word, const Word*, Word);
using Construct = Word* (__thiscall*)(Word*, Word, const Word*, Word);
using RowConstruct = Word* (__thiscall*)(Word*);
using Item = Word (__stdcall*)(Word*, Word);
using Value = Word (__stdcall*)(Word*, Word, Word);
using Color = Word (__stdcall*)(Word*, Word, Word, Word, Word, Word);
using Direction = Word (__stdcall*)(Word*, Word, Word, Word, Word, Word);
using Free = void (__cdecl*)(void*);

template<class T> static Word address(T* p) { return reinterpret_cast<Word>(p); }
static void word(Word value) { std::printf(" %08x", value); }
static void words(const Word* p, size_t n) { for (size_t i = 0; i < n; ++i) word(p[i]); }

struct MatrixReceiver {
    void** table;
    Word calls, incoming;
    Word* owner;
    Word moved;
    std::array<Word, 16> matrix;
};
struct WorldReceiver { void** table; MatrixReceiver* transform; Word calls; };

static Word __fastcall query(WorldReceiver* world, Word iid, Word* out) {
    ++world->calls;
    if (iid != 6) return 0;
    *out = address(world->transform);
    return 1;
}

static Word __stdcall matrix(MatrixReceiver* receiver, Word selector, Word* out) {
    ++receiver->calls;
    if (selector != 2) return 0;
    receiver->incoming = *out;
    *out = address(receiver->matrix.data());
    if (receiver->owner) receiver->owner[3] = receiver->moved;
    return 0xabcd0000;
}

static Word* construct_scratch(Construct entry, Word* owner, Word count, const Word* selectors,
                              Word world, Word scratch) {
    Word* result;
    __asm {
        mov eax, scratch
        mov dword ptr [esp-20h], eax
        push world
        push selectors
        push count
        mov ecx, owner
        call entry
        mov result, eax
    }
    return result;
}

static void owner_words(const BYTE* terrain, const Word* owner, const WorldReceiver* world, const MatrixReceiver* matrix_receiver,
                        Word* output) {
    std::memcpy(output, owner, 0x20);
    if (output[0] == address(terrain + 0x66184)) output[0] = 0x10066184;
    if (output[1] == address(world)) output[1] = 0x3d605000;
    if (output[2] == address(matrix_receiver)) output[2] = 0x3d605100;
    if (output[3]) output[3] = 0x3d601000;
}

static void seed_rows(Word* rows, Word mask) {
    for (Word i=0;i<20;++i) for (Word j=0;j<23;++j) rows[i*23+j] = 0xa5000000 | (i<<8) | j;
    for (Word i=0;i<20;++i) { rows[i*23]=0x50; rows[i*23+19]=0; rows[i*23+20]=0; rows[i*23+22]=mask; }
}

constexpr Word live[][3] = {
    {0,0xbf800000,0},{0,0x3f800000,0},{0x3f800000,0,0},{0xbf800000,0,0},
    {0,0,0xbf800000},{0,0,0x3f800000},{0xbf800000,0x3f800000,0xbf800000},
    {0x3f800000,0xbf800000,0x3f800000},
};

static bool run(const BYTE* terrain, const BYTE* ngi) {
    const auto create = reinterpret_cast<Create>(terrain + 0x4bd40);
    const auto construct = reinterpret_cast<Construct>(terrain + 0x4bd70);
    const auto row_construct = reinterpret_cast<RowConstruct>(terrain + 0x4ca60);
    const auto sync = reinterpret_cast<void (__cdecl*)()>(terrain + 0x4c9f0);
    const auto release = reinterpret_cast<Free>(terrain + 0x579c0);
    const auto* fp = *reinterpret_cast<const Word* const*>(terrain + 0x640f8);
    if (!fp || fp[0x8c / 4] != address(ngi + 0x1ca00)) return false;
    sync();
    const Word mask = *reinterpret_cast<const Word*>(terrain + 0x733f8);
    std::array<Word, 25> guarded;
    guarded.fill(0xa5a5a5a5);
    if (row_construct(guarded.data() + 1) != guarded.data() + 1) return false;
    std::printf("R"); word(mask); words(guarded.data(), guarded.size()); std::puts("");

    Word* empty = create(0, nullptr, 0);
    if (!empty || empty[4] || empty[5] != 20 || empty[6] || empty[7] || !empty[3]) return false;
    const auto* empty_rows = reinterpret_cast<const Word*>(empty[3]);
    std::printf("F"); word(empty[4]); word(empty[5]); word(empty[6]); word(empty[7]);
    word(empty_rows[0]); word(empty_rows[22]); std::puts("");
    release(reinterpret_cast<void*>(empty[3])); release(empty);

    std::array<void*, 9> matrix_table{};
    matrix_table[8] = reinterpret_cast<void*>(matrix);
    MatrixReceiver transform{matrix_table.data(), 0, 0, nullptr, 0, {
        0x40000000,0,0,0x40800000, 0,0x40400000,0,0x40a00000,
        0,0,0xbf800000,0x40c00000, 0,0,0,0x3f800000,
    }};
    std::array<void*, 1> world_table{reinterpret_cast<void*>(query)};
    WorldReceiver world{world_table.data(), &transform, 0};
    std::array<Word, 41> selectors{};
    for (Word i=0;i<selectors.size();++i) selectors[i]=i+3;
    selectors[1]=1;
    std::array<Word, 10> guarded_owner;
    guarded_owner.fill(0xa5a5a5a5);
    Word* owner = guarded_owner.data() + 1;
    for (Word count : {0u, 21u, 41u, 2u}) {
        guarded_owner.fill(0xa5a5a5a5);
        const Word prior_calls = world.calls;
        const Word receiver = count ? address(&world) : 0;
        if (construct_scratch(construct, owner, count, selectors.data(), receiver, 0x7fa12345) != owner) return false;
        Word normalized[8]; owner_words(terrain, owner, &world, &transform, normalized);
        std::printf("C"); word(count); word(guarded_owner.front()); words(normalized, 8); word(guarded_owner.back()); word(world.calls-prior_calls);
        const auto* rows = reinterpret_cast<const Word*>(owner[3]);
        if (!rows) return false;
        for (Word i = 0; i < owner[5]; ++i) { word(rows[i*23]); word(rows[i*23+22]); }
        for (Word i = 0; i < count; ++i) {
            const auto* r = rows + i*23;
            word(r[1]); words(r+2,4); words(r+9,3); word(r[19]); word(r[20]);
        }
        std::puts("");
        if (count != 2) release(reinterpret_cast<void*>(owner[3]));
    }
    const auto* table = reinterpret_cast<const Word*>(owner[0]);
    if (table[3] != address(terrain+0x4c0b0) || table[6] != address(terrain+0x4c1d0) ||
        table[9] != address(terrain+0x4c4d0) || table[12] != address(terrain+0x4c600) ||
        table[13] != address(terrain+0x4c670) || table[15] != address(terrain+0x4c750) ||
        table[18] != address(terrain+0x4c840)) return false;
    const auto color = reinterpret_cast<Color>(table[3]);
    const auto mode = reinterpret_cast<Value>(table[6]);
    const auto direction = reinterpret_cast<Direction>(table[9]);
    const auto allocate = reinterpret_cast<Item>(table[12]);
    const auto flags = reinterpret_cast<Value>(table[13]);
    const auto retire = reinterpret_cast<Item>(table[15]);
    const auto bit = reinterpret_cast<Value>(table[18]);
    auto* rows = reinterpret_cast<Word*>(owner[3]);
    seed_rows(rows, mask);
    if (allocate(owner, 3) != 2) return false;
    auto* row = rows + 2*23;
    std::array<Word, 20> trace{}; size_t n=0;
    trace[n++] = color(owner,2,0x80000000,0x3f000000,0x3db33333,0x7fa1b2c3);
    trace[n++] = direction(owner,2,0,0x3f800000,0x40000000,0x40400000);
    trace[n++] = direction(owner,2,1,0x40400000,0x3f800000,0x40000000);
    trace[n++] = direction(owner,2,2,0x3f800000,0x40000000,0x40400000);
    const Word row_address = address(row);
    trace[n++] = bit(owner,2,0) - row_address;
    trace[n++] = mode(owner,2,1);
    trace[n++] = flags(owner,2,0xc0000000);
    trace[n++] = flags(owner,2,0xa0000000);
    trace[n++] = mode(owner,2,0);
    trace[n++] = mode(owner,2,0);
    trace[n++] = mode(owner,2,1);
    trace[n++] = mode(owner,2,0);
    trace[n++] = bit(owner,2,1) - row_address;
    trace[n++] = retire(owner,2);
    trace[n++] = allocate(owner,4);
    std::array<Word,20*23> moved; moved.fill(0x11111111);
    transform.owner=owner; transform.moved=address(moved.data());
    trace[n++] = direction(owner,2,2,0x40400000,0x3f800000,0x40000000);
    if (owner[3] != address(moved.data())) return false;
    for (Word v : moved) if (v != 0x11111111) return false;
    owner[3]=address(rows); transform.owner=nullptr;
    std::printf("S"); word(static_cast<Word>(n)); words(trace.data(),n);
    word(transform.calls); word(transform.incoming); word(_mm_getcsr());
    Word normalized[8]; owner_words(terrain,owner,&world,&transform,normalized); words(normalized,8);
    words(rows,20*23); words(moved.data(),moved.size()); std::puts("");
    std::printf("L");
    for (const auto& v : live) {
        word(direction(owner,2,2,v[0],v[1],v[2])); words(row+9,3);
    }
    word(transform.calls); word(_mm_getcsr()); std::puts("");
    for (Word i=3;i<41;++i) {
        if (i==20 || i==40) {
            std::array<Word,40*23> before{};
            const Word old_cap=owner[5];
            std::memcpy(before.data(), reinterpret_cast<void*>(owner[3]), old_cap*0x5c);
            if (allocate(owner,i) != i) return false;
            rows=reinterpret_cast<Word*>(owner[3]);
            if (std::memcmp(before.data(),rows,old_cap*0x5c)) return false;
            std::printf("G"); word(owner[4]); word(owner[5]); word(rows[i*23]); word(rows[i*23+1]);
            word(rows[i*23+19]); word(rows[i*23+20]); word(rows[i*23+22]); std::puts("");
        } else if (allocate(owner,i) != i) return false;
    }
    retire(owner,0);
    if (allocate(owner,0x77) != 0) return false;
    std::printf("U"); word(owner[4]); word(owner[5]); word(rows[1]); word(rows[19]); word(rows[20]); std::puts("");
    release(reinterpret_cast<void*>(owner[3]));

    Word* mesh_owner = create(0, nullptr, address(&world));
    if (!mesh_owner) return false;
    Word* mesh_rows = reinterpret_cast<Word*>(mesh_owner[3]);
    seed_rows(mesh_rows, mask);
    std::printf("M");
    for (Word i=0;i<8;++i) {
        const Word id = allocate(mesh_owner,3);
        if (id != i) return false;
        word(id);
        word(flags(mesh_owner,id,i<6 ? 0x80000000 : 0x84000000));
        word(mode(mesh_owner,id,i>=6));
        word(bit(mesh_owner,id,0) - address(mesh_rows+i*23));
        word(direction(mesh_owner,id,0,live[i][0],live[i][1],live[i][2]));
    }
    owner_words(terrain,mesh_owner,&world,&transform,normalized); words(normalized,8);
    words(mesh_rows,20*23); std::puts("");
    if (mesh_owner[4] != 8 || mesh_owner[5] != 20 || mesh_owner[6] != 2 || mesh_owner[7] != 0) return false;
    release(mesh_rows); release(mesh_owner);
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || !load_gog_animesh_image(argv[1])) return 2;
    const auto* terrain = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Terrain.dll"));
    const auto* ngi = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    const unsigned saved = _mm_getcsr();
    _mm_setcsr(0x1f80);
    const bool ok = terrain && ngi && run(terrain, ngi);
    _mm_setcsr(saved);
    return ok ? 0 : 3;
}
