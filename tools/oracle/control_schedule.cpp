// Build with MSVC x86 /std:c++20 /O2 /W4 /WX /MT /EHsc from
// target/oracle/warbot-turret, outputting control-schedule.exe there.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Schedule = void (__thiscall*)(void*, Word);
using PutTarget = void (__thiscall*)(void*, Word);
using Deadline = void (__thiscall*)(void*, Word, Word);
using Inverse = void (__thiscall*)(void*);
constexpr size_t request = 61, response = 356, packetWords = request + response;
constexpr size_t deviceBase = 25, deviceWords = 12, finalBase = request + 8;
constexpr size_t traceBase = finalBase + 3 * deviceWords, traceWords = 13, maxTrace = 24;
constexpr Word poseKind = 1, updateKind = 2, finishKind = 3, offsetKind = 4;
static_assert(traceBase + maxTrace * traceWords == packetWords);

struct Host;
struct Stage {
    std::array<Word, 0x44 / 4> words{};
    Host* host{};
    Word id{};
};
struct Provider { Word* methods{}; Stage* stage{}; };
struct Device {
    std::array<Word, 5> row{}, binding{};
    std::array<Word, 9> authored{};
    std::array<Word, 2> table{};
    std::array<Word, 13> methods{};
    std::array<Word, 12> providerMethods{};
    Stage stage{};
    Provider provider{};
    std::array<Word, deviceWords> original{};
};

static float __fastcall offset(Stage*, void*);
static void __fastcall pose(Provider*, Word, Word, Word);
static void __fastcall update(Stage*, void*, Word);
static void __fastcall finish(Stage*, void*, Word);

struct Host {
    std::array<Word, 0x5c4 / 4> owner{};
    std::array<Stage*, 3> slots{};
    std::array<Device, 3> devices{};
    std::array<std::array<Word, traceWords>, maxTrace> trace{};
    std::array<Word, 13> mutation{};
    std::array<Word, 3> updates{};
    std::array<Word, 0x5c4 / 4> oldOwner{};
    std::array<Device, 3> guards{};
    Word mode{}, timeCount{}, tick{}, now{}, policy{}, matches{};
    std::array<Word, 4> times{};
    size_t traceCount{};
    bool mutated{}, failed{};
    Schedule calculate{}, sample{};
    PutTarget putTarget{};
    Deadline deadline{};
    Inverse inverse{};

    void observe(Word kind, Word id, Word arg) {
        if (traceCount >= trace.size() || id >= devices.size()) {
            failed = true;
            return;
        }
        const auto& d = devices[id];
        const auto& w = d.stage.words;
        trace[traceCount++] = {tick, kind, id, arg, w[0x0c/4], w[0x10/4], w[0x14/4],
                               w[0x2c/4], d.row[1], d.row[2], d.row[3],
                               owner[0x5c0/4], owner[0xd4/4]};
    }

    void mutate(Word kind, Word id) {
        if (mutated || mutation[0] != kind || mutation[1] != id) return;
        const Word occurrence = matches++;
        if (occurrence != mutation[2]) return;
        mutated = true;
        const Word mask = mutation[3];
        auto& w = devices[id].stage.words;
        if (mask & 1) w[0x0c/4] = mutation[4];
        if (mask & 2) w[0x10/4] = mutation[5];
        if (mask & 4) w[0x14/4] = mutation[6];
        if (mask & 8) w[0x2c/4] = (w[0x2c/4] & 0xffffff00u) | (mutation[7] & 0xffu);
        if (mask & 16) owner[0xd4/4] = mutation[8];
        if (mask & 32) owner[0x5c0/4] = mutation[9];
        if (mask & 64) {
            for (size_t i = 0; i < slots.size(); ++i) slots[i] = &devices[mutation[10+i]].stage;
        }
    }

    bool initialize(const std::array<Word, packetWords>& p) {
        mode = p[0]; timeCount = p[1]; policy = p[11];
        for (size_t i = 0; i < times.size(); ++i) times[i] = p[2+i];
        for (size_t i = 0; i < mutation.size(); ++i) mutation[i] = p[12+i];
        if (mode > 1 || timeCount < 1 || timeCount > 4 || p[6] > 3 || policy > 1 ||
            mutation[0] > finishKind || mutation[1] >= 3 || (mutation[3] & ~0x7fu) ||
            mutation[9] > 3 || mutation[10] >= 3 || mutation[11] >= 3 || mutation[12] >= 3)
            return false;
        for (size_t i = 0; i < slots.size(); ++i) {
            if (p[8+i] >= devices.size()) return false;
            slots[i] = &devices[p[8+i]].stage;
        }
        owner[0x5bc/4] = reinterpret_cast<Word>(slots.data());
        owner[0x5c0/4] = p[6];
        owner[0xd4/4] = p[7];
        for (size_t id = 0; id < devices.size(); ++id) {
            const size_t at = deviceBase + deviceWords * id;
            if (p[at+4] > 1 || p[at+5] > 3) return false;
            auto& d = devices[id];
            d.original = {p[at],p[at+1],p[at+2],p[at+3],p[at+4],p[at+5],
                          p[at+6],p[at+7],p[at+8],p[at+9],p[at+10],p[at+11]};
            d.row = {0,p[at+7],p[at+8],p[at+9],p[at+10]};
            d.authored[6] = p[at+6];
            d.authored[8] = p[at+5];
            d.binding = {reinterpret_cast<Word>(d.authored.data()), static_cast<Word>(id), 0, 0, p[at+4]};
            d.table = {0x10203040, reinterpret_cast<Word>(d.binding.data())};
            d.methods[0x28/4] = reinterpret_cast<Word>(&finish);
            d.methods[0x2c/4] = reinterpret_cast<Word>(&update);
            d.methods[0x30/4] = reinterpret_cast<Word>(&offset);
            d.providerMethods[0x28/4] = reinterpret_cast<Word>(&pose);
            d.provider = {d.providerMethods.data(), &d.stage};
            d.stage.host = this;
            d.stage.id = static_cast<Word>(id);
            auto& w = d.stage.words;
            w[0] = reinterpret_cast<Word>(d.methods.data());
            w[0x0c/4] = p[at]; w[0x10/4] = p[at+1]; w[0x14/4] = p[at+2];
            w[0x1c/4] = reinterpret_cast<Word>(d.row.data());
            w[0x20/4] = 1;
            w[0x28/4] = reinterpret_cast<Word>(d.table.data());
            w[0x2c/4] = p[at+3];
            w[0x40/4] = reinterpret_cast<Word>(&d.provider);
        }
        if (policy == 1) {
            constexpr std::array<Word, 4> replayTimes{0x4d165d25,0x4d165d2c,0x4d165d32,0x4d165d39};
            const auto& d = devices[0];
            const auto& w = d.stage.words;
            if (mode != 0 || timeCount != 4 || times != replayTimes || p[6] != 1 || p[8] != 0 ||
                mutation[0] != 0 || w[0x0c/4] != times[0] || w[0x10/4] != times[0] ||
                w[0x14/4] != 0x3f800000 || (w[0x2c/4] & 0xffu) != 1 ||
                d.binding[4] != 0 || d.authored[8] != 0 || d.authored[6] != 0x40200000 ||
                d.row[1] != 0 || d.row[2] != 0 || d.row[3] != 0 || (d.row[4] & 0xffu) != 0)
                return false;
        }
        // Keep separate guards for pointer-bearing structures. They remain at
        // their original addresses throughout the call.
        oldOwner = owner;
        for (size_t i = 0; i < devices.size(); ++i) {
            guards[i] = devices[i];
        }
        return true;
    }

    bool checkGuards() const {
        auto expectedOwner = oldOwner;
        expectedOwner[0xd4/4] = owner[0xd4/4];
        expectedOwner[0x5c0/4] = owner[0x5c0/4];
        if (owner != expectedOwner || owner[0x5c0/4] > 3) return false;
        for (const auto* slot : slots) {
            bool found = false;
            for (const auto& d : devices) if (slot == &d.stage) found = true;
            if (!found) return false;
        }
        for (size_t i = 0; i < devices.size(); ++i) {
            const auto& d = devices[i];
            const auto& g = guards[i];
            auto expectedWords = g.stage.words;
            for (size_t offset : {size_t(0x0c/4),size_t(0x10/4),size_t(0x14/4)})
                expectedWords[offset] = d.stage.words[offset];
            expectedWords[0x2c/4] = (expectedWords[0x2c/4] & 0xffffff00u) | (d.stage.words[0x2c/4] & 0xffu);
            auto expectedRow = g.row;
            for (size_t j = 1; j <= 3; ++j) expectedRow[j] = d.row[j];
            if (d.stage.words != expectedWords || d.row != expectedRow || d.binding != g.binding ||
                d.authored != g.authored || d.table != g.table || d.methods != g.methods ||
                d.providerMethods != g.providerMethods || d.provider.methods != g.provider.methods ||
                d.provider.stage != g.provider.stage || d.stage.host != g.stage.host || d.stage.id != g.stage.id)
                return false;
        }
        return true;
    }

    bool run(std::array<Word, packetWords>& p) {
        alignas(16) BYTE saved[512];
        const uint16_t cw = 0x007f;
        uint16_t status, control;
        __asm fxsave saved
        __asm fninit
        __asm fldcw cw
        if (policy == 1) {
            auto& d = devices[0];
            putTarget(d.row.data(), 0x3f000000);
            deadline(d.stage.words.data(), 0, 0x3f800000);
            inverse(d.stage.words.data());
        }
        for (tick = 0; tick < timeCount && !failed; ++tick) {
            now = times[tick];
            (mode == 0 ? calculate : sample)(owner.data(), now);
        }
        __asm fnstsw status
        __asm fnstcw control
        __asm fxrstor saved
        if (failed || control != cw || (status & 0x3800u) || !checkGuards()) return false;
        p[request] = static_cast<Word>(traceCount);
        p[request+1] = status; p[request+2] = control;
        p[request+3] = owner[0x5c0/4]; p[request+4] = owner[0xd4/4];
        for (size_t i = 0; i < slots.size(); ++i) p[request+5+i] = slots[i]->id;
        for (size_t id = 0; id < devices.size(); ++id) {
            const auto& d = devices[id];
            const auto& w = d.stage.words;
            const size_t at = finalBase + deviceWords * id;
            const std::array<Word, deviceWords> values{
                w[0x0c/4],w[0x10/4],w[0x14/4],w[0x2c/4],d.binding[4],d.authored[8],
                d.authored[6],d.row[1],d.row[2],d.row[3],d.row[4],d.original[11]};
            for (size_t i = 0; i < values.size(); ++i) p[at+i] = values[i];
        }
        for (size_t i = 0; i < traceCount; ++i)
            for (size_t j = 0; j < traceWords; ++j) p[traceBase+i*traceWords+j] = trace[i][j];
        return true;
    }
};

static float __fastcall offset(Stage* stage, void*)
{
    stage->host->observe(offsetKind, stage->id, 0);
    return 0.0f;
}

static void __fastcall pose(Provider* provider, Word node, Word value, Word weight)
{
    auto& stage = *provider->stage;
    if (node != stage.id || weight != 0x3f800000) stage.host->failed = true;
    stage.host->observe(poseKind, stage.id, value);
    stage.host->mutate(poseKind, stage.id);
}

static void __fastcall update(Stage* stage, void*, Word elapsed)
{
    auto& host = *stage->host;
    const Word id = stage->id;
    host.observe(updateKind, id, elapsed);
    auto& d = host.devices[id];
    Word target = d.original[11];
    if (host.policy == 1) {
        if (host.updates[id] >= 2) {
            host.failed = true;
            stage->words[0x10/4] = host.now;
            return;
        }
        target = host.updates[id] == 0 ? 0x3f400000 : 0x3f600000;
    }
    host.putTarget(d.row.data(), target);
    if (host.policy == 1) host.deadline(stage->words.data(), 0, 0x3f800000);
    else stage->words[0x10/4] = host.now;
    ++host.updates[id];
    host.mutate(updateKind, id);
}

static void __fastcall finish(Stage* stage, void*, Word now)
{
    stage->host->observe(finishKind, stage->id, now);
    stage->host->mutate(finishKind, stage->id);
}

int wmain(int argc, wchar_t** argv)
{
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto module = map_gog_image(argv[1], 299008, {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,0xdc,
        0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e,
    });
    if (!module) return 3;
    const auto base = reinterpret_cast<BYTE*>(module);
    const auto calculate = reinterpret_cast<Schedule>(base + 0x2d260);
    const auto sampleAll = reinterpret_cast<Schedule>(base + 0x2dc50);
    const auto putTarget = reinterpret_cast<PutTarget>(base + 0x2b370);
    const auto deadline = reinterpret_cast<Deadline>(base + 0x22120);
    const auto inverse = reinterpret_cast<Inverse>(base + 0x221b0);
    std::array<Word, packetWords> p;
    for (;;) {
        const size_t read = std::fread(p.data(), 1, sizeof(p), stdin);
        if (read == 0 && std::feof(stdin)) break;
        if (read != sizeof(p)) return 4;
        Host host{};
        host.calculate = calculate; host.sample = sampleAll; host.putTarget = putTarget;
        host.deadline = deadline; host.inverse = inverse;
        if (!host.initialize(p)) p[request] = 0xffffffffu;
        else if (!host.run(p)) return 5;
        if (std::fwrite(p.data(), 1, sizeof(p), stdout) != sizeof(p)) return 6;
    }
    FreeLibrary(module);
    return std::fflush(stdout) == 0 ? 0 : 7;
}
