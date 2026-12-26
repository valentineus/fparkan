// AniMesh.dll +0x142d0 and +0x0bcf0. Build x86 /std:c++20 /EHsc /W4 /WX /Od /MT.
// Binary stdin is a scenario DWORD. Output contains normalized words and x87.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using W = std::uint32_t;
using B = unsigned char;
constexpr W Z=0, O=0x3f800000, H=0x3f000000, T=0x40000000, N=0xbf800000, Q=0x7fc12345;
constexpr W Scene=0x35000, Events=8, Sample=8, Words=9+Events+Sample+2;
constexpr W Points[12][7] = {
    {Z,Z,Z,Z,Z,Z,Z}, {O,Z,Z,O,Z,Z,H}, {Z,Z,Z,T,Z,Z,H},
    {N,Z,Z,0x40400000,Z,Z,Z}, {Z,Z,Z,Z,Z,T,O}, {T,Z,Z,Z,Z,Z,Z},
    {Z,Z,Z,O,O,Z,Z}, {Q,Z,Z,Q,Z,Z,O}, {Z,Z,Z,Z,Z,Z,Q},
    {1,Z,Z,1,Z,Z,1}, {Z,0x80000000,Z,0x80000000,Z,0x80000000,0x80000000},
    {Z,Z,Z,T,T,T,0x3e800000}
};
constexpr W Spheres[4][4] = {{Z,Z,Z,Z},{O,Z,Z,H},{O,O,O,O},{T,Z,Z,H}};
constexpr W Caps[4] = {0,1,3,8};
struct Fpu { W control, status, tags, pointers[4]; B registers[80]; };
struct Provider { W* table; W id; };
using Allocate = void* (__cdecl*)(W);
using Release = void (__cdecl*)(void*);
using Children = W (__stdcall*)(void*, const W*, W**);
static_assert(sizeof(void*) == 4 && sizeof(Fpu) == 108);

struct Fixture {
    alignas(16) std::array<W, 0x2dc / 4> mesh{};
    std::array<W,6> providers{}, providers_b{}, scenes{}, scenes_b{};
    std::array<W,10> table{};
    std::array<Provider,4> objects{};
    std::array<W,7> point{};
    std::array<W,Events> calls{};
    W seed{}, n{};
    W* global{};
    Allocate allocate{};
    Release release{};
    static Fixture* active;
    static W __stdcall sphere(void* self, W mode, W* out) {
        auto& f = *active;
        W id = static_cast<Provider*>(self)->id;
        if (mode != 2 || id >= 4 || f.n >= Events) std::abort();
        for (W i=0;i<4;++i) if (out[i] != 0) std::abort();
        f.calls[f.n++] = id;
        if (f.n == 1) {
            if (f.seed % 3 == 0) {
                f.mesh[0x2d4/4] = reinterpret_cast<W>(f.providers_b.data());
                f.mesh[0x2c4/4] = reinterpret_cast<W>(f.scenes_b.data());
            }
            if (f.seed % 5 == 0) f.mesh[0x2d8/4] = (f.seed / 5) % 6;
        }
        if (f.n == 2 && f.seed % 13 == 0) f.global[2] = 0;
        std::memcpy(out, Spheres[id], 16);
        if (f.seed % 17 == 0) out[3] = Q;
        if (f.seed % 19 == 0) out[0] = 1;
        return f.seed ^ id;
    }
    void init(W s, bool direct, W* descriptor) {
        seed=s; global=descriptor;
        point = {};
        std::memcpy(point.data(), Points[s % 12], 28);
        table[9] = reinterpret_cast<W>(&sphere);
        for (W id=0;id<4;++id) objects[id] = {table.data(), id};
        for (W i=0;i<6;++i) {
            for (W extra=0;extra<2;++extra) {
                W id=(s/3+i*3+extra)%4;
                auto& p = extra ? providers_b : providers;
                auto& sc = extra ? scenes_b : scenes;
                p[i] = (s+i)%7 == 0 ? 0 : reinterpret_cast<W>(&objects[id]);
                sc[i] = Scene + 4*((s+i+extra)%3);
            }
        }
        mesh[0x2d4/4]=reinterpret_cast<W>(providers.data());
        mesh[0x2c4/4]=reinterpret_cast<W>(scenes.data());
        mesh[0x2d8/4]=(s+2)%6;
        (void)direct;
    }
};
Fixture* Fixture::active = nullptr;

static void run(B* image, W packet, W* reply, B* registers) {
    bool direct = (packet & 0x80000000u) != 0;
    W seed = packet & 0x7fffffffu, cap = Caps[seed%4];
    W old_count = cap ? (seed/4)%(cap+1) : 0;
    bool cold = seed == 0 && !direct;
    Fixture f{};
    f.allocate = reinterpret_cast<Allocate>(image+0x19466);
    f.release = reinterpret_cast<Release>(image+0x1935d);
    auto* flags = image+0x27078;
    *flags = cold ? 0xa4 : 0xa5;
    W* global = reinterpret_cast<W*>(image+0x27178);
    W local[4] = {0x87654321,0,0,0};
    W* desc = direct ? local : global;
    if (!direct) { desc[0]=cold ? 0 : reinterpret_cast<W>(image+0x2061c); desc[1]=desc[2]=desc[3]=0; }
    if (cap && !cold) {
        auto* data=static_cast<W*>(f.allocate(cap*4));
        if (!data) std::abort();
        for (W i=0;i<cap;++i) data[i]=0xabc00000u+i;
        desc[1]=reinterpret_cast<W>(data); desc[2]=old_count; desc[3]=cap;
    }
    f.init(seed, direct, global);
    W requested = (seed/32)%10 == 9 ? 0xffffffffu : (seed/32)%10;
    W result=0, out=0x1234;
    Fpu start{0x007f,0,0xffff,{},{}}, saved{}, finish{};
    Fixture::active=&f;
    __asm { fnsave [saved] }
    __asm { frstor [start] }
    if (seed & 0x20) {
        __asm { fld dword ptr [O] }
    }
    if (direct) {
        void* entry=image+0xbcf0;
        W* d=desc;
        __asm {
            push requested
            mov ecx, d
            call entry
            mov result, eax
        }
    } else {
        auto call=reinterpret_cast<Children>(image+0x142d0);
        auto* output=reinterpret_cast<W*>(out);
        result=call(reinterpret_cast<B*>(f.mesh.data())+4, f.point.data(), &output);
        out=reinterpret_cast<W>(output);
    }
    __asm { fnsave [finish] }
    __asm { frstor [saved] }
    Fixture::active=nullptr;
    std::memset(reply,0,Words*4);
    reply[0]=result; reply[1]=*flags; reply[2]=desc[0];
    reply[3]=desc[1] != 0; reply[4]=desc[2]; reply[5]=desc[3];
    reply[6]=out == 0x1234 ? 0 : out == desc[1] ? 1 : 2;
    reply[7]=f.mesh[0x2d8/4]; reply[8]=f.n;
    for (W i=0;i<f.n;++i) reply[9+i]=f.calls[i];
    W valid = !desc[1] ? 0 : direct ?
        ((requested+1u)>cap ? old_count : cap) : desc[2];
    auto* data=reinterpret_cast<W*>(desc[1]);
    for (W i=0;i<Sample && i<valid;++i) reply[9+Events+i]=data[i];
    reply[Words-2]=finish.status & 0xffff; reply[Words-1]=finish.tags & 0xffff;
    std::memcpy(registers,finish.registers,80);
    if (data) f.release(data);
    if (!direct) desc[1]=desc[2]=desc[3]=0;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    auto* image=reinterpret_cast<B*>(load_gog_animesh_image(argv[1]));
    if (!image) return 3;
    if (_setmode(_fileno(stdin),_O_BINARY)<0 || _setmode(_fileno(stdout),_O_BINARY)<0) return 4;
    for (;;) {
        W seed;
        auto n=std::fread(&seed,1,4,stdin);
        if (!n && std::feof(stdin)) return 0;
        if (n != 4) return 5;
        std::array<W,Words> reply{}; B regs[80];
        run(image,seed,reply.data(),regs);
        if (std::fwrite(reply.data(),1,sizeof(reply),stdout)!=sizeof(reply) ||
            std::fwrite(regs,1,80,stdout)!=80) return 6;
    }
}
