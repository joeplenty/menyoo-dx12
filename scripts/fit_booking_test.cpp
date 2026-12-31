// Standalone MSVC regression test. Run with no game or launcher.
// Compile this file alone so the tests call the adapter's real private helpers.
#include "../src/suppressor/fit_booking.cpp"
#include <stdio.h>
#include <stdlib.h>

namespace {
unsigned checks = 0;
#define CHECK(expr) do { ++checks; if (!(expr)) { \
    fprintf(stderr, "%s:%d failed: %s\n", __FILE__, __LINE__, #expr); exit(1); \
} } while (false)

constexpr uint64_t body[] = {0x0000000080000000ull, 0xE7577BA440D8AFD4ull};
constexpr uint64_t swapped[] = {0x8000000000000000ull, 0x40D8AFD4E7577BA4ull};
constexpr uint64_t wrong[] = {body[0], body[1] ^ 1};
constexpr uint32_t mount = 0x23B49915u;
constexpr uint32_t part = 0xD0517E67u;
static_assert(kSlotSize == 56);

void put(uint8_t* data, unsigned i, const uint64_t owner[2], uint32_t slot, int64_t fits) {
    auto* p = data + i * kSlotSize;
    // Nonzero, distinct bytes in the opaque fields catch truncated copies.
    memset(p, static_cast<uint8_t>(0x41 + i), kSlotSize);
    memcpy(p, owner, 16);
    memcpy(p + 0x20, &fits, sizeof fits);
    memcpy(p + 0x30, &slot, sizeof slot);
}

void expectSlot(const SlotList& slots, int result, int index = -1) {
    uint8_t guarded[kSlotSize + 2];
    memset(guarded, 0x33, sizeof guarded);
    Booking report{-1, 0, 1, 42};
    CHECK(selectSlot(slots, body, mount, guarded + 1, report) == result);
    CHECK(guarded[0] == 0x33 && guarded[kSlotSize + 1] == 0x33);
    CHECK(report.offered == (result == -4 ? 0u : slots.count));
    CHECK(report.code == -1 && report.route == 1 && report.tx == 42);
    if (index >= 0) {
        CHECK(result == 0 && static_cast<unsigned>(index) < slots.count);
        CHECK(memcmp(guarded + 1, slots.data + index * kSlotSize, kSlotSize) == 0);
    } else {
        uint8_t unchanged[kSlotSize];
        memset(unchanged, 0x33, sizeof unchanged);
        CHECK(result != 0 && memcmp(guarded + 1, unchanged, sizeof unchanged) == 0);
    }
}

void slotsAndOwners() {
    const uint64_t half[] = {body[0], swapped[1]};
    const uint64_t reversed[] = {body[1], body[0]};
    CHECK(fitsOwner(body, body));
    CHECK(fitsOwner(swapped, body));
    CHECK(fitsOwner(body, swapped));
    CHECK(!fitsOwner(half, body));
    CHECK(!fitsOwner(reversed, body));
    CHECK(!fitsOwner(wrong, body));
    CHECK(swapWords(body[0]) == swapped[0] && swapWords(body[1]) == swapped[1]);

    SlotList slots{};
    slots.capacity = 4;
    slots.data = slots.own;
    expectSlot(slots, 5);
    slots.count = 4;
    put(slots.data, 0, wrong, mount, 1);
    put(slots.data, 1, body, mount ^ 1, 1);
    put(slots.data, 2, half, mount, 0);
    put(slots.data, 3, reversed, mount, 1);
    expectSlot(slots, 5);
    put(slots.data, 3, swapped, mount, 0);
    expectSlot(slots, 6);
    put(slots.data, 2, body, mount, -1);
    expectSlot(slots, 6);
    put(slots.data, 3, swapped, mount, 1);
    expectSlot(slots, 0, 3);
    put(slots.data, 2, body, mount, 0x100000000ll);
    expectSlot(slots, 0, 2);
    slots.count = 2;
    expectSlot(slots, 5);  // stale descriptors past the end

    slots.capacity = 1;
    expectSlot(slots, -4);
    slots.capacity = slots.count = 5;
    expectSlot(slots, -4);  // inline storage contains exactly four slots
    slots.data = nullptr;
    expectSlot(slots, -4);
    uint8_t external[256 * kSlotSize + 1]{};
    slots.data = external + 1;  // even unaligned descriptors must be readable
    slots.capacity = slots.count = 256;
    put(slots.data, 255, swapped, mount, INT64_MAX);
    expectSlot(slots, 0, 255);
    slots.capacity = slots.count = 257;
    expectSlot(slots, -4);
}

constexpr uint64_t candidates[] = {wrong[0], wrong[1], body[0], body[1]};
void ownerSelection() {
    SlotList s{};
    s.capacity = 4;
    s.data = s.own;
    CHECK(selectOwner(s, mount, candidates, 2) == -1);
    s.count = 1;
    put(s.data, 0, swapped, mount, 0);
    CHECK(selectOwner(s, mount, candidates, 2) == 1);
    CHECK(selectOwner(s, mount, candidates, 1) == -1);
    CHECK(selectOwner(s, mount, body, 1) == 0);
    CHECK(selectOwner(s, mount ^ 1, candidates, 2) == -1);
    CHECK(selectOwner(s, mount, nullptr, 2) == -1);
    CHECK(selectOwner(s, mount, candidates, 0) == -1);
    CHECK(selectOwner(s, mount, candidates, 17) == -1);
    constexpr uint64_t duplicate[] = {body[0],body[1],body[0],body[1]};
    constexpr uint64_t aliases[] = {body[0],body[1],swapped[0],swapped[1]};
    CHECK(selectOwner(s, mount, duplicate, 2) == -1);
    CHECK(selectOwner(s, mount, aliases, 2) == -1);
    s.count = 3;
    put(s.data, 1, body, mount, 1);
    put(s.data, 2, wrong, mount ^ 1, 1);
    CHECK(selectOwner(s, mount, candidates, 2) == 1);
    put(s.data, 2, wrong, mount, -1);
    CHECK(selectOwner(s, mount, candidates, 2) == -1);
    CHECK(selectOwner(s, mount, candidates, 1) == 0);
    s.capacity = 1;
    CHECK(selectOwner(s, mount, candidates, 2) == -1);
    s.capacity = s.count = 5;
    CHECK(selectOwner(s, mount, candidates, 2) == -1);
    s.data = nullptr;
    CHECK(selectOwner(s, mount, candidates, 2) == -1);
    uint8_t external[256 * kSlotSize + 1]{};
    s.data = external + 1;
    s.capacity = s.count = 256;
    uint64_t many[32]{};
    for (unsigned i = 0; i < 16; ++i) many[2*i] = i+1;
    put(s.data, 255, many + 30, mount, 1);
    CHECK(selectOwner(s, mount, many, 16) == 15);
    put(s.data, 254, many, mount, 0);
    CHECK(selectOwner(s, mount, many, 16) == -1);
    s.capacity = s.count = 257;
    CHECK(selectOwner(s, mount, many, 1) == -1);
}

uint8_t mockStorage[5*kSlotSize]{};
int findCalls, releases, mode;
uint8_t __fastcall fakeFind(uint64_t query, uint32_t item, int64_t amount,
                            SlotList* s, void* def, void* snapshot) {
    ++findCalls;
    CHECK(query == 42 && item == part && amount == 1 && !def && !snapshot);
    CHECK(s && s->capacity == 4 && s->data == s->own && !s->count);
    if (mode) {
        s->data = mockStorage;
        s->capacity = 5;
    }
    s->count = 1;
    put(s->data, 0, swapped, mount, 0);
    if (mode == 2) return 0; // failed search must discard even a populated list
    if (mode == 3) s->count = 6;
    if (mode == 4) {
        s->count = 2;
        put(s->data, 1, wrong, mount, 1);
    }
    return 1;
}
void __fastcall fakeRelease(void* p) {
    CHECK(p == mockStorage);
    ++releases;
}
void ownerQueries() {
    for (mode = 0; mode <= 4; ++mode) {
        findCalls = releases = 0;
        CHECK(queryOwner(42, mount, part, candidates, 2, fakeFind, fakeRelease) ==
              (mode < 2 ? 1 : -1));
        CHECK(findCalls == 1 && releases == (mode ? 1 : 0));
    }
}

void lmbCompatibility() {
    // LMB spin_fixes: only critical_lock is substituted in the add table.
    const Sig* lock = nullptr;
    for (const auto& sig : kAddSigs) if (sig.rva == kAddLock) lock = &sig;
    CHECK(lock);
    Booking b{};
    const auto allowed = [](uintptr_t target){return target == 0x100009u;};
    const auto deny = [](uintptr_t){return false;};
    const uint8_t ttas[12] = {0xe9,4,0,0,0,0xcc,0xcc,0xcc,0xcc,0xcc,0xcc,0xcc};
    CHECK(addCompatible(*lock, lock->b, 0x100000, deny, b));
    CHECK(b.hostLock == 0);
    CHECK(!addCompatible(*lock, ttas, 0x100000, deny, b));
    CHECK(!addCompatible(*lock, ttas, 0x100001, allowed, b));
    CHECK(addCompatible(*lock, ttas, 0x100000, allowed, b));
    CHECK(b.hostLock == 1);
    CHECK(hostName(LR"(C:\LMB\larp-znver5.exe)"));
    CHECK(hostName(L"larp.exe"));
    CHECK(!hostName(L"other-larp.exe"));
    CHECK(!hostName(L"larp-launcher.exe"));
    CHECK(!hostName(L"larp.exe.dll"));
    for (const auto& sig : kAddSigs) {
        Booking r{};
        CHECK(addCompatible(sig, sig.b, 0x100000, deny, r));
        CHECK(addCompatible(sig, ttas, 0x100000, allowed, r) == (sig.rva == kAddLock));
    }
    for (size_t i=0; i<12; ++i) {
        uint8_t invalid[12];
        memcpy(invalid, ttas, sizeof invalid);
        invalid[i] ^= 1;
        CHECK(!addCompatible(*lock, invalid, 0x100000, allowed, b));
    }
    const uint8_t via[14] = {0xff,0x25,0,0,0,0,9,0,16,0,0,0,0,0};
    CHECK(isHostRelay(via, allowed));
    CHECK(!isHostRelay(via, deny));
    for (size_t i=0; i<sizeof via; ++i) {
        uint8_t invalid[14];
        memcpy(invalid, via, sizeof invalid);
        invalid[i] ^= 1;
        CHECK(!isHostRelay(invalid, allowed));
    }
    const int failures[] = {3,6};
    for (int first : failures) {
        Booking r{};
        int attempts=0;
        CHECK(addPart(true,r,[&]{return first;},[&]{
            ++attempts;
            return addCompatible(*lock,ttas,0x100000,allowed,r) ? 0 : -3;
        }) == 0);
        CHECK(r.first==first && r.route==2 && r.hostLock && attempts==1);
    }
}

void routes() {
    // Matrix of normal receipts, occupancy and direct-add receipts. No retry
    // is permitted after acceptance, invalid data or an unavailable inventory.
    struct Case { int code; bool empty, occupied; };
    constexpr Case cases[] = {
        {-4,false,false}, {-3,false,false}, {-2,false,false}, {-1,false,false},
        {0,false,false}, {1,false,false}, {2,false,false}, {3,true,true},
        {4,false,false}, {5,false,false}, {6,true,true}, {7,false,false},
    };
    constexpr int replies[] = {0, 3, -1, -3, -4};
    for (const auto& first : cases) {
        for (unsigned busy = 0; busy < 2; ++busy) {
            const bool direct = busy ? first.occupied : first.empty;
            for (const auto next : replies) {
                Booking report{};
                int normalCalls = 0, namedCalls = 0;
                int r = addPart(busy != 0, report, [&] {
                    CHECK(++normalCalls == 1 && !namedCalls);
                    report.route = 1;
                    report.offered = 3;
                    report.tx = first.code == 0 ? 77u : 0u;
                    return first.code;
                }, [&] {
                    CHECK(++namedCalls == 1 && normalCalls == 1);
                    CHECK(report.route == 2 && report.tx == 0);
                    if (next == 0) report.tx = 88u;
                    return next;
                });
                CHECK(r == (direct ? next : first.code));
                CHECK(normalCalls == 1 && namedCalls == (direct ? 1 : 0));
                CHECK(report.route == (direct ? 2u : 1u) && report.offered == 3);
                CHECK(report.tx == (r == 0 ? (direct ? 88u : 77u) : 0u));
            }
        }
    }
}

void invalidInputs() {
    // A fake header checks version gating without reaching the game.
    uint8_t dummy[512]{};
    const auto base = reinterpret_cast<uint64_t>(dummy);
    CHECK(!buildMatches(base));
    const uint32_t pe=0x80, stamp=0x6AF783D4;
    memcpy(dummy+0x3C,&pe,4);
    CHECK(!buildMatches(base));
    memcpy(dummy+pe+8,&stamp,4);
    CHECK(buildMatches(base));
    memset(dummy,0,sizeof dummy);
    constexpr uint64_t zero[2]{};
    auto reject = [](uint64_t b, const uint64_t* ped, uint32_t inv,
                     const uint64_t* owner, uint32_t slot, uint32_t item, int expected) {
        Booking report{77, 99, 1, 88};
        menyoo_fit_booking(b, ped, inv, owner, slot, item, 1, &report);
        CHECK(report.code == expected);
        CHECK(!report.offered && !report.route && !report.tx);
    };
    menyoo_fit_booking(base, swapped, 1, body, mount, part, 1, nullptr);
    reject(0, swapped, 1, body, mount, part, -1);
    reject(base, nullptr, 1, body, mount, part, -1);
    reject(base, zero, 1, body, mount, part, -1);
    reject(base, swapped, 0, body, mount, part, -1);
    reject(base, swapped, UINT32_MAX, body, mount, part, -1);
    reject(base, swapped, 1, nullptr, mount, part, -1);
    reject(base, swapped, 1, zero, mount, part, -1);
    reject(base, swapped, 1, body, 0, part, -1);
    reject(base, swapped, 1, body, mount, 0, -1);
    reject(base, swapped, 1, body, mount, part, -3);
    CHECK(menyoo_fit_owner(0, swapped, mount, part, candidates, 2) == -1);
    CHECK(menyoo_fit_owner(base, nullptr, mount, part, candidates, 2) == -1);
    CHECK(menyoo_fit_owner(base, zero, mount, part, candidates, 2) == -1);
    CHECK(menyoo_fit_owner(base, swapped, 0, part, candidates, 2) == -1);
    CHECK(menyoo_fit_owner(base, swapped, mount, 0, candidates, 2) == -1);
    CHECK(menyoo_fit_owner(base, swapped, mount, part, nullptr, 2) == -1);
    CHECK(menyoo_fit_owner(base, swapped, mount, part, candidates, 0) == -1);
    CHECK(menyoo_fit_owner(base, swapped, mount, part, candidates, 17) == -1);
    CHECK(menyoo_fit_owner(base, swapped, mount, part, candidates, 2) == -1);
}
} // namespace

int main() {
    slotsAndOwners();
    ownerSelection();
    ownerQueries();
    lmbCompatibility();
    routes();
    invalidInputs();
    printf("fit_booking: %u checks passed (offline slot selection, routing and input validation)\n", checks);
}
