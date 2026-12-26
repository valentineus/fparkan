// x86 witness for Control.dll 0x27170 and the raw CPT writes at 0x28130.
// Build with the x86 Native Tools environment, /std:c++20 /O2 /W4 /WX /MT.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = std::uint32_t;
using Rebuild = void (__fastcall*)(void*, void*);
using Find = Word (__fastcall*)(void*, Word, Word);
using Init = void (__cdecl*)();
using Construct = void* (__fastcall*)(void*, void*);
constexpr std::array<BYTE, 32> sha{
    0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,0xdc,
    0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e,
};
constexpr unsigned rows = 8, steps = 3, stack_at = 68, request_words = stack_at + 27;
constexpr unsigned max_finds = (rows - 2) * 3;
constexpr unsigned reply_words = 76, stack_bytes = 96, step_bytes = reply_words * 4 + stack_bytes;
static_assert(step_bytes == 400);

template<typename T> T read(const void* p, unsigned at) {
    T value;
    std::memcpy(&value, static_cast<const BYTE*>(p) + at, sizeof(T));
    return value;
}
template<typename T> void write(void* p, unsigned at, T value) {
    std::memcpy(static_cast<BYTE*>(p) + at, &value, sizeof(T));
}
struct Legacy {
    Word control, status, tags;
    std::array<Word, 4> pointers;
    std::array<std::array<BYTE, 10>, 8> st;
};
static_assert(sizeof(Legacy) == 108);

void pack_stack(BYTE* out, const Legacy& state) {
    const Word tags = state.tags & 0xffff;
    Word abridged = 0;
    for (unsigned i=0; i<8; ++i) if (((tags >> (2*i)) & 3) != 3) abridged |= 1u << i;
    write(out,0,state.control & 0xffff); write(out,4,state.status & 0xffff);
    write(out,8,tags); write(out,12,abridged);
    std::memcpy(out + 16, state.st.data(), 80);
}

struct Fixture {
    std::array<BYTE, 0x184> turret{};
    std::array<BYTE, 0x600> control{};
    std::array<BYTE, 8> owner{};
    std::array<BYTE, 12> descriptor{};
    std::array<std::array<BYTE, 0x14>, rows> bindings{}, tracks{};
    std::array<std::array<BYTE, 0x24>, rows> authored{};
    std::array<std::array<BYTE, 0x184>, rows> devices{};
    std::array<std::array<BYTE, 4>, rows> descriptors{};
    std::array<void*, rows> device_ptrs{};
    std::array<void*, rows + 2> primary{}, secondary{};
    std::array<void*, 0x48/4> control_table{};
    std::array<void*, 5> child_table{};
    std::array<BYTE, 0x184> child{};
    std::array<std::array<Word, 2>, max_finds> finds{};
    unsigned find_count{}, child_reads{};
    Find native_find{};

    static Fixture* active;
    static Word __fastcall find(void* self, Word tag, Word cursor) {
        auto& f = *active;
        if (f.find_count >= max_finds || self != f.control.data() + 0xc) std::abort();
        f.finds[f.find_count++] = {tag, cursor};
        return f.native_find(self, tag, cursor);
    }
    static float __fastcall child_value(void* self, void*, Word selector) {
        auto& f = *active;
        if (self != f.child.data() || selector != 9) std::abort();
        ++f.child_reads;
        return 1.0f;
    }
    Word index(void* pointer) const {
        if (!pointer) return 0xffffffff;
        for (unsigned i=0; i<rows; ++i) if (pointer == device_ptrs[i]) return i;
        std::abort();
    }
    bool init(const std::array<Word, request_words>& r, BYTE* image) {
        if (r[0] == 0 || r[0] > steps || r[1] > 255 || r[16] > rows) return false;
        for (unsigned i=0; i<steps; ++i) if (r[25+i] > rows) return false;
        if (r[1] == 0 && r[25] < 2) return false;
        const auto construct = reinterpret_cast<Construct>(image + 0x27050);
        if (construct(turret.data(), nullptr) != turret.data() ||
            read<void*>(turret.data(),0) != image + 0x3caf8 ||
            read<Word>(turret.data(),0x50) != 0x200 || turret[0xac] != 0 ||
            read<Word>(turret.data(),0x9c) != 0x3f000000 ||
            read<Word>(turret.data(),0xcc) != 0 || read<Word>(turret.data(),0xdc) != 0) return false;
        for (unsigned i=0; i<rows; ++i) {
            if (r[28+i] >= rows) return false;
            write(authored[i].data(),0xc,r[36+4*i]);
            write(bindings[i].data(),0,authored[i].data());
            write(bindings[i].data(),8,r[38+4*i]);
            write(bindings[i].data(),0xc,r[39+4*i]);
            write(bindings[i].data(),0x10,r[37+4*i]);
            write(tracks[i].data(),0,r[28+i]);
            write(descriptors[i].data(),0,r[17+i]);
            write(devices[i].data(),0x48,descriptors[i].data());
            device_ptrs[i] = devices[i].data();
        }
        for (unsigned i=0; i<primary.size(); ++i) {
            primary[i] = i < rows ? device_ptrs[i] : nullptr;
            secondary[i] = i < rows ? device_ptrs[rows-1-i] : nullptr;
        }
        native_find = reinterpret_cast<Find>(image + 0x2c3c0);
        control_table[0x44/4] = reinterpret_cast<void*>(find);
        write(control.data(),0xc,control_table.data());
        write(control.data(),0x5bc,device_ptrs.data());
        write(control.data(),0x5c0,r[16]);
        write(owner.data(),4,bindings.data());
        write(descriptor.data(),8,r[2]);
        write(turret.data(),0x1c,tracks.data());
        write(turret.data(),0x28,owner.data());
        write(turret.data(),0x3c,control.data());
        write(turret.data(),0x48,descriptor.data());
        for (unsigned i=0; i<3; ++i) {
            write(turret.data(),0x9c+4*i,r[6+i]);
            write(turret.data(),0xb8+4*i,r[9+i]);
        }
        write(turret.data(),0xac,static_cast<BYTE>(r[1]));
        write(turret.data(),0x34,r[12]); write(turret.data(),0xe4,r[13]);
        write(turret.data(),0xec,r[14]); write(turret.data(),0xf0,r[15]);
        write(turret.data(),0xc8,primary.data()); write(turret.data(),0xcc,Word{3});
        write(turret.data(),0xd0,static_cast<Word>(primary.size()));
        write(turret.data(),0xd8,secondary.data()); write(turret.data(),0xdc,Word{3});
        write(turret.data(),0xe0,static_cast<Word>(secondary.size()));
        child_table[4] = reinterpret_cast<void*>(child_value);
        write(child.data(),0,child_table.data());
        return true;
    }
};
Fixture* Fixture::active = nullptr;

void call_rebuild(Rebuild rebuild, void* turret, Legacy& state) {
    alignas(16) BYTE host[512]{};
    Legacy* image = &state;
    __asm fxsave host
    __asm { mov eax, image }
    __asm { frstor [eax] }
    rebuild(turret, nullptr);
    __asm { mov eax, image }
    __asm { fnsave [eax] }
    __asm fxrstor host
}
void call_preserving_host(Rebuild fn, void* turret) {
    alignas(16) BYTE host[512]{};
    __asm fxsave host
    fn(turret, nullptr);
    __asm fxrstor host
}

bool run(const std::array<Word, request_words>& r, BYTE* image, BYTE* reply,
         const std::array<Word, 3>& original_axes) {
    Fixture f;
    if (!f.init(r, image)) return false;
    Fixture::active = &f;
    const auto rebuild = reinterpret_cast<Rebuild>(image + 0x27170);
    const auto publish_points = reinterpret_cast<Rebuild>(image + 0x28130);
    const auto init_axes = reinterpret_cast<Init>(image + 0x293f0);
    auto* globals = reinterpret_cast<Word*>(image + 0x48070);
    if (r[3] == 0 && r[4] == 0 && r[5] == 0) {
        for (unsigned i=0; i<3; ++i) globals[i] = original_axes[i];
    } else if (r[3] == 0x3f800000 && r[4] == r[3] && r[5] == r[3]) {
        init_axes();
        for (unsigned i=0; i<3; ++i) if (globals[i] != r[3]) return false;
    } else {
        // Synthetic inputs change the three data words only.
        for (unsigned i=0; i<3; ++i) globals[i] = r[3+i];
    }
    Legacy stack{};
    std::memcpy(&stack, r.data() + stack_at, sizeof(stack));
    for (unsigned step=0; step<r[0]; ++step) {
        write(f.turret.data(),0x20,r[25+step]);
        const auto before = f.turret;
        const auto old_primary = f.primary, old_secondary = f.secondary;
        const auto control_before = f.control;
        const auto bindings_before = f.bindings;
        const auto tracks_before = f.tracks;
        const auto authored_before = f.authored;
        const auto devices_before = f.devices;
        const auto descriptors_before = f.descriptors;
        f.find_count = 0;
        call_rebuild(rebuild, f.turret.data(), stack);
        if (f.control != control_before || f.bindings != bindings_before || f.tracks != tracks_before ||
            f.authored != authored_before || f.devices != devices_before || f.descriptors != descriptors_before) return false;
        for (unsigned i=0; i<f.turret.size(); ++i) {
            const bool changed = (i >= 0x9c && i < 0xa8) || i == 0xac ||
                (i >= 0xb8 && i < 0xc4) || (i >= 0xcc && i < 0xd0) || (i >= 0xdc && i < 0xe0);
            if (!changed && f.turret[i] != before[i]) return false;
        }
        const Word pc = read<Word>(f.turret.data(),0xcc), sc = read<Word>(f.turret.data(),0xdc);
        if (pc > rows-2 || sc != pc) return false;
        for (unsigned i=pc; i<f.primary.size(); ++i)
            if (f.primary[i] != old_primary[i] || f.secondary[i] != old_secondary[i]) return false;
        BYTE* out = reply + step * step_bytes;
        for (unsigned i=0; i<3; ++i) {
            write(out,4*i,read<Word>(f.turret.data(),0x9c+4*i));
            write(out,12+4*i,read<Word>(f.turret.data(),0xb8+4*i));
        }
        write(out,24,Word{f.turret[0xac]}); write(out,28,pc); write(out,32,sc);
        for (unsigned i=0; i<pc; ++i) write(out,36+4*i,f.index(f.primary[i]));
        for (unsigned i=0; i<sc; ++i) write(out,68+4*i,f.index(f.secondary[i]));
        write(out,100,Word{f.find_count});
        for (unsigned i=0; i<f.find_count; ++i) {
            write(out,104+8*i,f.finds[i][0]); write(out,108+8*i,f.finds[i][1]);
        }
        if (r[25+step] >= 2) {
            // A separate single child exercises the native CPT stores even if
            // a rebuilt primary list contains null entries.
            const auto saved = f.turret;
            void* child = f.child.data();
            write(f.turret.data(),0xc8,&child); write(f.turret.data(),0xcc,Word{1});
            f.child_reads = 0;
            call_preserving_host(publish_points, f.turret.data());
            if (f.child_reads != 2) return false;
            write(out,296,read<Word>(f.child.data(),0x110));
            write(out,300,read<Word>(f.child.data(),0x114));
            f.turret = saved;
        }
        pack_stack(out + 304, stack);
    }
    for (unsigned i=0; i<3; ++i) globals[i] = original_axes[i];
    return true;
}
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const HMODULE module = map_gog_image(argv[1], 299008, sha);
    if (!module) return 2;
    auto* image = reinterpret_cast<BYTE*>(module);
    if (read<void*>(image + 0x3caf8,4) != image + 0x27170) return 3;
    const std::array<Word, 3> axes{read<Word>(image,0x48070), read<Word>(image,0x48074), read<Word>(image,0x48078)};
    if (axes != std::array<Word,3>{0,0,0}) return 4;
    _setmode(_fileno(stdin),_O_BINARY); _setmode(_fileno(stdout),_O_BINARY);
    std::array<Word, request_words> request{};
    for (;;) {
        const auto n = std::fread(request.data(),1,sizeof(request),stdin);
        if (n == 0 && std::feof(stdin)) break;
        if (n != sizeof(request)) return 5;
        std::array<BYTE, steps * step_bytes> reply{};
        if (!run(request,image,reply.data(),axes)) return 6;
        if (std::fwrite(reply.data(),1,reply.size(),stdout) != reply.size()) return 7;
    }
    FreeLibrary(module);
    return 0;
}
