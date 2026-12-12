// iron3d 0x56f50, Behavior 0x29810 and World3D 0x153a0 ask the clan's research
// table about each active component. Supply the two table methods only.
namespace unitCost {
constexpr uint32_t limit = 64;
struct Header { uint32_t present, ore, power; };
struct Row {
    uint32_t count, kind, mode, learned, enabled, ore, power, order;
};
struct Node {
    uint32_t table, count;
    Node* children;
    BYTE archive[32], key[32];
    uint32_t kind;
    BYTE tail[40];
};
static_assert(sizeof(Node) == 0x78 && sizeof(Row) == 32 && sizeof(Header) == 12);

bool validSize(uint32_t length)
{
    return length >= sizeof(Header) + sizeof(Row) && length <= sizeof(Header) + limit * sizeof(Row)
        && (length - sizeof(Header)) % sizeof(Row) == 0;
}

struct Table {
    void** methods;
    Row* rows;
    const BYTE* keys[limit];
    uint32_t length, calls;
    bool invalid;
};

int32_t __stdcall find(Table* t, const BYTE* key)
{
    for (uint32_t i = 0; i < t->length; ++i) {
        if (key != t->keys[i]) continue;
        auto& row = t->rows[i];
        if (row.order) t->invalid = true;
        row.order = ++t->calls;
        return row.mode == 0 ? -1 : static_cast<int32_t>(i);
    }
    t->invalid = true;
    return -1;
}

BYTE __stdcall read(Table* t, uint32_t index, uint32_t* out)
{
    if (index >= t->length || t->rows[index].order != t->calls || !t->calls) {
        t->invalid = true;
        return 0;
    }
    auto& row = t->rows[index];
    row.order |= ++t->calls << 16;
    if (row.mode == 1) return 0;
    const uint32_t words[8] = {row.learned, 0, row.enabled, 0, 0, row.power, row.ore, 0};
    std::memcpy(out, words, sizeof(words));
    return 1;
}

// The packet is in file order. Direct siblings must be contiguous in memory.
bool build(Table& t, Node* nodes, Node* current, uint32_t& index, uint32_t& freeSlot)
{
    if (index >= t.length) return false;
    const auto& row = t.rows[index];
    if (row.count > t.length - freeSlot || row.mode > 2 || row.order) return false;
    current->count = row.count;
    current->kind = row.kind;
    current->key[0] = static_cast<BYTE>(index + 1);
    t.keys[index++] = current->key;
    if (row.count) current->children = nodes + freeSlot;
    freeSlot += row.count;
    for (uint32_t i = 0; i < row.count; ++i) {
        if (!build(t, nodes, current->children + i, index, freeSlot)) return false;
    }
    return true;
}

Status invoke(void* entry, BYTE* packet, uint32_t length, uint16_t& control, uint32_t& result)
{
    Header header;
    std::memcpy(&header, packet, sizeof(header));
    if (header.present > 1) return Status::invalidPacket;
    Row rows[limit];
    std::memcpy(rows, packet + sizeof(header), length - sizeof(header));
    void* methods[] = {nullptr, nullptr, reinterpret_cast<void*>(find), reinterpret_cast<void*>(read)};
    Table table{};
    table.methods = methods;
    table.rows = rows;
    table.length = (length - sizeof(header)) / sizeof(Row);
    Node nodes[limit]{}, before[limit];
    uint32_t index = 0, freeSlot = 1;
    if (!build(table, nodes, nodes, index, freeSlot) || index != table.length) return Status::invalidPacket;
    std::memcpy(before, nodes, sizeof(nodes));
    using Entry = uint32_t (__thiscall *)(Node*, Table*, uint32_t*, uint32_t*);
    result = reinterpret_cast<Entry>(entry)(nodes, header.present ? &table : nullptr, &header.ore, &header.power);
    control = readControlWord();
    if (table.invalid || std::memcmp(nodes, before, sizeof(nodes))) return Status::invalidMemory;
    std::memcpy(packet, &header, sizeof(header));
    std::memcpy(packet + sizeof(header), rows, length - sizeof(header));
    return Status::success;
}
} // namespace unitCost
