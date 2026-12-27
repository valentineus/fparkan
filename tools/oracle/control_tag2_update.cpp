// Control.dll 0x29ca0, including the native 0x2a190 and 0x2a8c0 callees.
#include "gog_camera.h"
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = std::uint32_t;
constexpr unsigned inputs = 53, outputs = 150;
using Request = std::array<Word, inputs>;
using Reply = std::array<Word, outputs>;
struct Fixture {
    const Request* input;
    Reply* output;
    unsigned events{};
    bool valid{true};
};
Fixture* active;
void* getter;

void event(Word kind, Word value) {
    auto& f = *active;
    if (f.events >= 32) { f.valid = false; return; }
    (*f.output)[63 + 2*f.events] = kind;
    (*f.output)[64 + 2*f.events] = value;
    ++f.events;
}
void __stdcall record_resource(Word selector) { event(2, selector); }
// Preserve the original thiscall registers and x87 result of the getter.
__declspec(naked) void resource_bridge() {
    __asm {
        pushfd
        pushad
        mov eax, [esp + 40]
        push eax
        call record_resource
        popad
        popfd
        jmp dword ptr [getter]
    }
}
Word __fastcall kind(void*, void*) { event(1, 0); return (*active->input)[14]; }
// Lookup returns the scene pointer, supplied by the map object.
Word* __stdcall lookup_scene(Word* map, Word id) {
    event(3, id);
    return (*active->input)[16] ? reinterpret_cast<Word*>(map[1]) : nullptr;
}
Word __fastcall query(Word*, Word selector, Word**) { event(4, selector); return 0; }
Word __fastcall identity(Word* self, void*) { event(6, 0); return self[1]; }
Word __fastcall position(Word*, Word* pair, Word selector, Word* out, const BYTE* context) {
    if (selector != 2 || pair[0] != 0x55 || pair[1] != 0 ||
        context == nullptr) active->valid = false;
    event(7, pair[0]);
    std::memcpy(out, active->input->data() + 20, 12);
    return 1;
}
int __stdcall mesh_matrix(Word*, Word node, Word mode, Word** matrix) {
    if (node != 0) active->valid = false;
    event(8, mode);
    static Word identity_matrix[16] = {
        0x3f800000,0,0,0, 0,0x3f800000,0,0, 0,0,0x3f800000,0, 0,0,0,0x3f800000
    };
    *matrix = identity_matrix;
    return 1;
}

Word __stdcall scene_transform(Word* scene, Word selector, Word** matrix) {
    event(5, selector);
    *matrix = reinterpret_cast<Word*>(scene[1]);
    return 0;
}

bool run(const Request& r, BYTE* control, Reply& out) {
    if (r[11] > 3 || r[12] >= 3 || r[8] > 255 || r[50] > 1 ||
        ((r[52] & ~0x3fu) != 0x1f80 && (r[52] & ~0x3fu) != 0x9f80)) return false;
    for (unsigned i=0; i<3; ++i)
        if (r[40+i] >= 3 || r[37+i] > 1) return false;
    // The fixture exercises the 0x2a190 state-1 leaf. A zero row is
    // allowed only when the update cannot enter the advancement path.
    if (r[37+r[12]] == 0 && r[7] != 0) return false;
    if (r[37+r[12]] != 0 && r[11] == 0 && !(r[13] & 0x02000000)) return false;
    if (r[37+r[12]] != 0 && (r[13] & 0x02000000)) {
        for (unsigned i=0; i<r[11]; ++i)
            if (!(r[43+r[40+i]] & 0x40) && r[37+i] != 1) return false;
    }
    if (!(r[13] & 0x02000000) && r[11] != 0) {
        bool any = false;
        for (unsigned i=0; i<r[11]; ++i) any |= (r[43+r[40+i]] & 0x40) == 0;
        if (!any) return false;
    }
    out.fill(0);
    std::copy(r.begin(), r.end(), out.begin());
    std::array<Word, 0x184/4> device{};
    std::array<Word, 0x548/4> owner{};
    std::array<Word, 12> device_ops{}, map_ops{}, scene_ops{}, owner_ops{}, position_ops{}, mesh_ops{};
    std::array<Word, 2> map{}, scene{}, owner_source{}, position_source{}, mesh{};
    std::array<Word, 16> target_matrix{
        0x3f800000,0,0,0, 0,0x3f800000,0,0, 0,0,0x3f800000,0, 0,0,0,0x3f800000
    };
    target_matrix[3] = r[17]; target_matrix[7] = r[18]; target_matrix[11] = r[19];
    std::array<Word, 9> cpt{0,0,0,0,0,0,r[23],r[24],r[25]};
    std::array<std::array<Word, 3>, 3> cpt_table{};
    for (auto& entry : cpt_table) entry = {reinterpret_cast<Word>(cpt.data()),0,0};
    std::array<std::array<Word, 5>, 3> tracks{}, bindings{};
    std::array<Word, 3> row_states{r[37],r[38],r[39]};
    for (unsigned i=0; i<3; ++i) {
        tracks[i] = {r[40+i],0x3e800000,0x3f000000,0x3f400000,0};
        bindings[i][3] = r[46+i]; bindings[i][4] = r[43+i];
    }
    std::array<Word, 2> binding_table{0,reinterpret_cast<Word>(bindings.data())};
    std::array<Word, 4> descriptor{};
    descriptor[2] = r[13];
    device_ops[2] = reinterpret_cast<Word>(kind);
    device_ops[4] = reinterpret_cast<Word>(resource_bridge);
    map_ops[11] = reinterpret_cast<Word>(lookup_scene);
    scene_ops[0] = reinterpret_cast<Word>(query);
    scene_ops[8] = reinterpret_cast<Word>(scene_transform);
    owner_ops[9] = reinterpret_cast<Word>(identity);
    position_ops[3] = reinterpret_cast<Word>(position);
    mesh_ops[4] = reinterpret_cast<Word>(mesh_matrix);
    map[0] = reinterpret_cast<Word>(map_ops.data()); map[1] = reinterpret_cast<Word>(scene.data());
    scene[0] = reinterpret_cast<Word>(scene_ops.data()); scene[1] = reinterpret_cast<Word>(target_matrix.data());
    owner_source[0] = reinterpret_cast<Word>(owner_ops.data()); owner_source[1] = 0x55;
    position_source[0] = reinterpret_cast<Word>(position_ops.data());
    mesh[0] = reinterpret_cast<Word>(mesh_ops.data());
    owner[0x1c/4] = reinterpret_cast<Word>(owner_source.data());
    owner[0x28/4] = reinterpret_cast<Word>(position_source.data());
    owner[0x20/4] = reinterpret_cast<Word>(mesh.data());
    owner[0x40/4] = reinterpret_cast<Word>(map.data());
    owner[0x58/4] = reinterpret_cast<Word>(cpt_table.data());
    owner[0x53c/4] = owner[0x540/4] = owner[0x544/4] = 0x3f800000;
    device[0] = reinterpret_cast<Word>(device_ops.data());
    device[0x0c/4] = r[1]; device[0x14/4] = r[2]; device[0x170/4] = r[3];
    device[0x17c/4] = r[4]; device[0x10/4] = r[5]; device[0x4c/4] = r[6];
    device[0x50/4] = r[7]; device[0x118/4] = r[8]; device[0x120/4] = r[9];
    device[0x124/4] = r[10]; device[0x20/4] = r[11]; device[0x128/4] = r[12];
    device[0x11c/4] = r[0]; device[0x3c/4] = reinterpret_cast<Word>(owner.data());
    device[0x1c/4] = reinterpret_cast<Word>(tracks.data());
    device[0x28/4] = reinterpret_cast<Word>(binding_table.data());
    device[0x48/4] = reinterpret_cast<Word>(descriptor.data());
    device[0x12c/4] = reinterpret_cast<Word>(row_states.data());
    device[0x108/4] = 0x1234; device[0x10c/4] = 0;
    for (unsigned i=0; i<11; ++i) device[0x54/4+i] = r[26+i];
    const auto before = device;
    const auto old_tracks = tracks;
    Fixture fixture{&r, &out}; active = &fixture;
    void* entry = control + 0x29ca0;
    void* self = device.data();
    const Word elapsed = r[15], mxcsr = r[52], seed = r[51];
    const std::uint16_t cw = 0x007f;
    Word final_mxcsr;
    alignas(16) BYTE host[512], state[108];
    __asm {
        fxsave host
        fninit
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fninit
        fldcw cw
        ldmxcsr mxcsr
    }
    if (r[50]) { __asm fld dword ptr [seed] }
    __asm {
        push elapsed
        mov ecx, self
        call entry
        stmxcsr final_mxcsr
        fnsave state
        fxrstor host
    }
    active = nullptr;
    auto expected = before;
    for (unsigned offset : {0x10u,0x4cu,0x50u,0x11cu,0x120u,0x124u,0x128u,0x170u,0x17cu})
        expected[offset/4] = device[offset/4];
    if (!fixture.valid || device != expected) return false;
    out[0] = device[0x11c/4]; out[3] = device[0x170/4]; out[4] = device[0x17c/4];
    out[5] = device[0x10/4]; out[6] = device[0x4c/4]; out[7] = device[0x50/4];
    out[8] = device[0x118/4] & 0xff; out[9] = device[0x120/4]; out[10] = device[0x124/4];
    out[12] = device[0x128/4];
    for (unsigned i=0; i<3; ++i) {
        out[37+i] = row_states[i];
        if (tracks[i][0] != old_tracks[i][0] || tracks[i][4] != old_tracks[i][4]) return false;
        for (unsigned j=0; j<3; ++j) out[53+3*i+j] = tracks[i][1+j];
    }
    out[62] = fixture.events;
    std::uint16_t sw, tags;
    std::memcpy(&sw,state+4,2); std::memcpy(&tags,state+8,2);
    // Store the FPU image after all event words.
    out[127] = sw; out[128] = tags;
    std::memcpy(out.data()+129,state+28,80);
    out[149] = final_mxcsr;
    return true;
}
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    auto module = load_gog_camera_image(argv[1], GogCameraImage::control);
    if (!module) return 3;
    auto* control = reinterpret_cast<BYTE*>(module);
    auto* ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    auto** fast = *reinterpret_cast<BYTE***>(control+0x3b0a8);
    if (!ngi || fast[0x34/4] != ngi+0x1d7b0 || fast[0x1c/4] != ngi+0x240a0) return 4;
    getter = control + 0x21d00;
    _setmode(_fileno(stdin),_O_BINARY); _setmode(_fileno(stdout),_O_BINARY);
    Request request{};
    for (;;) {
        const auto n = std::fread(request.data(),1,sizeof(request),stdin);
        if (!n && std::feof(stdin)) break;
        Reply reply{};
        if (n != sizeof(request) || !run(request,control,reply)) return 5;
        if (std::fwrite(reply.data(),1,sizeof(reply),stdout) != sizeof(reply)) return 6;
    }
    FreeLibrary(module);
    return 0;
}
