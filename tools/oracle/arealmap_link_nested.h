// Fixtures for the nested current-area branch of ArealMap.dll 0x23240.
// Included after the shared position-oracle helpers.
struct NestedPolygon {
    std::array<Word, 24> vertices{};
    Word count = 0;
};

static NestedPolygon nested_polygon(Word shape, bool target, Word index) {
    NestedPolygon polygon;
    if (!target && shape == 5) return polygon;
    if (!target && shape == 2) {
        const float points[][2] = {{0,0},{10,0},{10,10},{7,10},{7,3},{3,3},{3,10},{0,10}};
        polygon.count = 8;
        for (Word i = 0; i < polygon.count; ++i) {
            polygon.vertices[i*3] = bits(points[i][0]);
            polygon.vertices[i*3+1] = bits(points[i][1]);
        }
        return polygon;
    }
    const float x = target && index == 0 ? (shape == 1 ? 13.0f : shape == 3 ? 11.999f : shape == 4 ? 12.0f : 10.0f) : 10.0f;
    const float source[][2] = {{0,0},{10,0},{10,10},{0,10}};
    const float adjacent[][2] = {{x,0},{20,0},{20,10},{x,10}};
    polygon.count = 4;
    for (Word i = 0; i < polygon.count; ++i) {
        const float reversed[][2] = {{x,0},{x,10},{20,10},{20,0}};
        polygon.vertices[i*3] = bits(target ? (shape == 7 ? reversed[i][0] : adjacent[i][0]) : source[i][0]);
        polygon.vertices[i*3+1] = bits(target ? (shape == 7 ? reversed[i][1] : adjacent[i][1]) : source[i][1]);
    }
    return polygon;
}

static void run_nested(Reply& reply) {
    using Construct = Word (__fastcall*)(Word*);
    using ConstructNested = void (__fastcall*)(Word*);
    using Link = Word (__thiscall*)(Word*, Word);
    using Clear = Word (__thiscall*)(Word*, Word);
    const auto construct = reinterpret_cast<Construct>(const_cast<BYTE*>(image) + 0x29900);
    const auto construct_nested = reinterpret_cast<ConstructNested>(const_cast<BYTE*>(image) + 0x4040);
    const auto link = reinterpret_cast<Link>(const_cast<BYTE*>(image) + 0x23240);
    std::array<Word, 0x1cc / 4> system{};
    std::array<Word, 2 * 0x78 / 4> rows{};
    std::array<std::array<Word, 9>, 2> raw{};
    std::array<Word, 4> edges{UINT32_MAX,UINT32_MAX,1,0};
    std::array<std::array<Word, 0x80 / 4>, 2> owners{};
    std::array<std::array<Word, 2 * 0xa0 / 4>, 2> children{};
    std::array<std::array<Word, 0x14 / 4>, 1> groups{};
    std::array<Word, 2> choices = input[6] == 7
        ? std::array<Word, 2>{0,1} : std::array<Word, 2>{0x00030000,0x00030001};
    std::array<std::array<Word, 8>, 2> neighbors{};
    std::array<std::array<NestedPolygon, 2>, 2> polygons;
    CHECK(input[1] <= 2 && input[3] <= 2 && input[5] <= 2 && input[6] <= 7 && input[7] <= 2);
    system[0] = ptr(image) + 0x39810;
    system[0x28/4] = 2; system[0x30/4] = ptr(rows.data());
    system[0x1a4/4] = system[0x1a8/4] = bits(20);
    system[0x1b0/4] = system[0x1b4/4] = bits(0.05f);
    system[0x1bc/4] = system[0x1c0/4] = 1;
    Word descriptor = 1u << 22;
    std::uint16_t candidate = 0;
    system[0x1c4/4] = ptr(&descriptor); system[0x1c8/4] = ptr(&candidate);
    for (Word i = 0; i < 2; ++i) {
        Word* row = rows.data() + i * 0x78/4;
        CHECK(construct(row) == ptr(row));
        row[1] = ptr(raw[i].data()); raw[i][8] = input[i ? 4 : 2];
        row[0x10/4] = ptr(edges.data());
        row[0x4c/4] = ptr(owners[i].data());
        owners[i][0x34/4] = i ? input[5] : input[1];
        owners[i][0x3c/4] = ptr(children[i].data());
        owners[i][0x78/4] = ptr(groups.data());
        for (Word j = 0; j < 2; ++j) {
            Word* child = children[i].data() + j * 0xa0/4;
            construct_nested(child);
            polygons[i][j] = nested_polygon(input[6], i != 0, j);
            child[1] = bits(i ? 15.0f : 5.0f); child[2] = bits(5); child[3] = 0;
            child[0x10/4] = polygons[i][j].count;
            child[0x14/4] = polygons[i][j].count ? ptr(polygons[i][j].vertices.data()) : 0x11111111;
            child[0x18/4] = 0x22222222;
            child[0x54/4] = polygons[i][j].count;
            child[0x5c/4] = ptr(polygons[i][j].vertices.data());
            child[0x68/4] = polygons[i][j].count;
            child[0x70/4] = ptr(neighbors[i].data());
        }
        row[2] = polygons[i][0].count;
        row[3] = ptr(polygons[i][0].vertices.data());
    }
    for (Word i = 0; i < 8; ++i) neighbors[0][i] = (i == 1 || input[6] == 6) ? 1 : UINT32_MAX;
    if (input[3] != 1) rows[0x78/4 + 0x4c/4] = 0;
    if (input[3] == 2) edges[3] = UINT32_MAX;
    groups[0][1] = input[5]; groups[0][3] = ptr(choices.data());
    for (Word i = 0; i < 4; ++i) {
        objects[i] = {object_table.data(), i, {0,1,2}};
        object_list[i] = (field(i,0) & 1) ? ptr(&objects[i]) : 0;
    }
    auto* round = reinterpret_cast<Word*>(ptr(image) + 0x3d0c0);
    auto* rng = reinterpret_cast<Word*>(ptr(image) + 0x3ffcc);
    round[0] = 0x11223344; round[1] = 0x55667788; *rng = input[48];
    event_count = 0;
    const WORD cw = 0x007f;
    const Word seed = 0x3fc00000;
    struct FpuImage { Word control, status, tags, pointers[4]; BYTE st[8][10]; } fpu{};
    __asm { fninit }
    // FNINIT leaves the physical register contents unchanged.
    __asm { fldz }
    __asm { fldz }
    __asm { fldz }
    __asm { fldz }
    __asm { fldz }
    __asm { fldz }
    __asm { fldz }
    __asm { fldz }
    __asm { fninit }
    __asm { fldcw cw }
    __asm { fld dword ptr [seed] }
    const Word result = link(system.data(), 0);
    __asm { fnsave fpu }
    reply[2] = result == ptr(image) + 0x43420 ? 0x10043420 : result;
    const Word offsets[] = {0x28,0x2c,0x30,0x34,0x38,0x3c,0x40,0x44,0x54,0x58,0x5c};
    for (Word i = 0; i < 11; ++i) {
        const Word value = rows[offsets[i]/4];
        reply[11+i] = (offsets[i] == 0x44 || offsets[i] == 0x5c) ? Word(value != 0) : value;
    }
    reply[3] = round[0]; reply[4] = round[1]; reply[5] = fpu.status & 0xffff;
    reply[6] = fpu.tags & 0xffff; std::memcpy(reply.data()+7, fpu.st[0], 10);
    reply[40] = fpu.control & 0xffff;
    std::memcpy(reply.data()+41, fpu.st, sizeof(fpu.st));
    reply[10] = event_count;
    for (Word i = 0; i < event_count; ++i) std::copy(events[i].begin(), events[i].end(), reply.begin()+90+i*5);
    reply[3290] = *rng;
    const Word child_offsets[] = {0x40,0x44,0x48,0x4c,0x10,0x14,4,8,12,0x30,0x34,0x38,0x3c,0x54,0x7c,0x80,0x84,0x90,0x94,0x98};
    auto clear_records = reinterpret_cast<Clear>(const_cast<BYTE*>(image) + 0x4280);
    auto clear_pairs = reinterpret_cast<Clear>(const_cast<BYTE*>(image) + 0x4230);
    for (Word j = 0; j < 2; ++j) {
        Word* child = children[0].data() + j * 0xa0/4;
        Word* out = reply.data() + 3291 + j*128;
        const auto pointer = [child](Word value) -> Word {
            if (!value) return 0;
            if (value == child[0x5c/4]) return 1;
            if (value == child[0x84/4]) return 2;
            if (value == child[0x98/4]) return 3;
            return 4;
        };
        for (Word i = 0; i < 20; ++i) {
            const Word value = child[child_offsets[i]/4];
            const Word offset = child_offsets[i];
            out[i] = (offset == 0x4c || offset == 0x14) ? pointer(value)
                : (offset == 0x84 || offset == 0x98) ? Word(value != 0) : value;
        }
        out[100] = pointer(child[0x18/4]);
        const Word pairs = child[0x7c/4], records = child[0x90/4];
        CHECK(pairs <= 8 && records <= 16);
        if (pairs) std::memcpy(out+20, reinterpret_cast<const void*>(child[0x84/4]), pairs*8);
        if (records) std::memcpy(out+36, reinterpret_cast<const void*>(child[0x98/4]), records*16);
        clear_records(child+0x8c/4, 0); clear_pairs(child+0x78/4, 0);
    }
    clear_records(rows.data()+0x50/4, 0);
}
