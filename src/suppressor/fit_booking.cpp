// Local story-mode weapon attachment adapter. Parts of this file adapted from
// ACDevkit/Kerosene src/wallet.cpp, 0c50f92, copyright (c) 2026 ACDevkit and
// the Kerosene contributors. MIT, see LICENSE-Kerosene. No cash code or patching.
// Compile as MSVC C++ to preserve Kerosene's exception boundary and mutex cleanup.
#include <stdint.h>
#include <stddef.h>
#include <string.h>
#include <windows.h>

namespace {
struct alignas(16) Ped { uint64_t id[2]; };
struct Booking {
    int32_t code; uint32_t offered, route, tx;
    int32_t first = -99;
    uint32_t failedCheck = 0, hostLock = 0;
};
static_assert(sizeof(Booking)==28 && sizeof(void*)==8);
constexpr uint64_t kPedHandleOff = 0x9C;
constexpr uint64_t kEntityFromHandleRva = 0x050AB0D0;  // entity* (uint32 handle)
constexpr uint64_t kReadyRva = 0x00129270;        // uint32 (uint32 ped[+0x0C], uint64 ped[+0x10]): the inventory is usable
struct Sig { uint32_t rva; uint8_t b[12]; };
constexpr uint64_t kPedEntityRva = 0x0526E340;      // entity* (const 16-byte ped reference*)
constexpr uint64_t kNoTransactionRva = 0x0AB3CD80;  // uint32: the transaction id the game uses for "none"
constexpr uint64_t kQueryOff = 0x198;               // inventory -> its transaction query
constexpr uint32_t kPayReason = 0xBC9403C8u;        // the reason the game files a cash credit under
using PedEntityFn = uint64_t(__fastcall*)(const Ped* ref);
using EntityFn = uint64_t(__fastcall*)(uint32_t handle);
using ReadyFn = uint32_t(__fastcall*)(uint32_t id, uint64_t storage);
const Sig kCoreSigs[] = {
    {uint32_t(kEntityFromHandleRva), {0x48, 0x83, 0xEC, 0x28, 0xE8, 0x17, 0x00, 0x00, 0x00, 0x48, 0x85, 0xC0}},
    {uint32_t(kReadyRva), {0x48, 0x89, 0xD0, 0x48, 0x85, 0xD2, 0x74, 0x0A, 0x89, 0xCA, 0x48, 0x89}},
    {uint32_t(kPedEntityRva), {0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x86, 0x8F, 0x1C, 0xFB, 0x48, 0x85}},
    {0x011FC939, {0x8B, 0x05, 0x41, 0x04, 0x94, 0x09, 0x89, 0x02, 0xC3, 0xCC, 0xCC, 0xCC}},  // mov eax,[kNoTransactionRva]
};
constexpr uint64_t kNewTransactionRva = 0x02EC2410;  // tx* (query*, uint32 reason, uint8 flags)
constexpr uint64_t kFindSlotsRva = 0x008F8C70;       // uint8 (query*, uint32 item, int64 amount, SlotList*, definition*, null): each slot and what fits in it
constexpr uint64_t kMakeChangeRva = 0x02EBA520;      // void (out change, uint32 item, int64 amount, slot*, uint32 slot id, uint8, uint32 reason, const uint8 id[16], uint64, uint8)
constexpr uint64_t kAddChangeRva = 0x015A4F20;       // void (tx*, change*, uint8 flags)
constexpr uint64_t kFreeChangeRva = 0x00BFE920;      // void (change*)
constexpr uint64_t kCommitRva = 0x00DAABA0;          // void (query*, uint32* transaction, tx**): the game owns the tx from here
constexpr uint64_t kFreeRva = 0x04D9C130;            // void (void*)
constexpr uint64_t kNoItemIdRva = 0x0ABB6900;        // 16 bytes: the instance id the game uses for "a new one"
constexpr uint64_t kTxChangesOff = 0x16C;            // tx -> uint32 how many changes it holds
const Sig kBankPaySigs[] = {
    {uint32_t(kNewTransactionRva), {0x48, 0x83, 0xEC, 0x28, 0x89, 0xD0, 0x48, 0x8D, 0x54, 0x24, 0x27, 0x44}},
    {uint32_t(kFindSlotsRva), {0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81}},
    {uint32_t(kMakeChangeRva), {0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x48}},
    {uint32_t(kAddChangeRva), {0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0x18, 0x02, 0x00, 0x00}},
    {uint32_t(kFreeChangeRva), {0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48}},
    {uint32_t(kCommitRva), {0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xD6, 0x49, 0x8B}},
    {uint32_t(kFreeRva), {0xE9, 0x1B, 0x00, 0x00, 0x00, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC}},
    {0x02EC48AE, {0xC5, 0xF8, 0x28, 0x05, 0x4A, 0x20, 0xCF, 0x07, 0x48, 0x8D, 0x4C, 0x24}},  // vmovaps xmm0,[kNoItemIdRva]
};
constexpr uint32_t kSlotSize = 0x38;
// The list the slot search fills: it starts on its own four slots and moves to the game's heap when there are more.
struct alignas(16) SlotList {
    uint32_t capacity, count;
    uint8_t* data;
    uint8_t own[4 * kSlotSize];
};
static_assert(offsetof(SlotList, data) == 0x08 && offsetof(SlotList, own) == 0x10, "slot list layout");
using NewTransactionFn = uint64_t(__fastcall*)(uint64_t query, uint32_t reason, uint8_t flags, uint32_t zero);  // #125: r9 is passed (0)
using FindSlotsFn = uint8_t(__fastcall*)(uint64_t query, uint32_t item, int64_t amount, SlotList* out, void* definition, void* snapshot);
using MakeChangeFn = void(__fastcall*)(void* change, uint32_t item, int64_t amount, const uint8_t* slot, uint32_t slotId, uint8_t, uint32_t reason,
                                       const uint8_t* id, uint64_t, uint8_t);
using AddChangeFn = void(__fastcall*)(uint64_t tx, void* change, uint8_t flags);
using FreeChangeFn = void(__fastcall*)(void* change);
using CommitFn = void(__fastcall*)(uint64_t query, uint32_t* transaction, uint64_t* tx);
using FreeFn = void(__fastcall*)(void* p);
using DeleteTransactionFn = void(__fastcall*)(uint64_t tx, uint32_t freeIt);

// A character's own inventory, as the game files it.
struct Purse {
    uint64_t inventory = 0, storage = 0, query = 0;
    uint32_t id = 0;
    bool same(const Purse& o) const { return inventory == o.inventory || (query && query == o.query) || (id == o.id && storage == o.storage); }
};

struct AddRequestFields {
    uint32_t reason = 0xE4DF46D5u;  // joaat("default")
    uint32_t reserved[6] = {};
    uint32_t item = 0;
    int32_t quantity = 0;
    uint32_t parent[4] = {};
    uint32_t slot = 0;
    uint32_t flags = 0;
    uint32_t options = 0;
    uintptr_t additionalData = 0;  // at 0x40: options ends at 0x40, already 8-aligned (no padding before it)
};
static_assert(offsetof(AddRequestFields, quantity) == 0x20 && offsetof(AddRequestFields, parent) == 0x24 &&
              offsetof(AddRequestFields, slot) == 0x34 && offsetof(AddRequestFields, additionalData) == 0x40, "the add request's layout");
constexpr uint64_t kAddManager = 0x0A922BD8, kAddMutex = 0x0AAD44E0, kAddLock = 0x00004B40, kAddUnlock = 0x04D9DAB0;
constexpr uint64_t kAddFind = 0x00B44D50, kAddConstruct = 0x05A76220, kAddFill = 0x03EA46A0, kAddValidate = 0x03EA4B70;
constexpr uint64_t kAddThread = 0x055DB994, kAddSubmit = 0x0583D700, kAddSubmitImpl = 0x01B111B0, kAddDestroy = 0x00BFE920;
const Sig kAddSigs[] = {
    {uint32_t(kAddFind), {0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8D, 0xB1, 0x00, 0x78}},
    {uint32_t(kAddConstruct), {0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC}},
    {uint32_t(kAddFill), {0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x50, 0x8B, 0x01, 0x48, 0x8D, 0x5C}},
    {uint32_t(kAddValidate), {0x48, 0x83, 0xEC, 0x28, 0x89, 0xCA, 0xB1, 0x01, 0xE8, 0xA3, 0x13, 0x01}},
    {uint32_t(kAddThread), {0x45, 0x33, 0xC0, 0x33, 0xC9, 0x41, 0x8D, 0x50, 0x02, 0xE9, 0x52, 0x1B}},
    {uint32_t(kAddSubmit), {0xE9, 0xAB, 0x3A, 0x2D, 0xFC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC}},
    {uint32_t(kAddSubmitImpl), {0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0x18, 0x02, 0x00, 0x00}},
    {uint32_t(kAddDestroy), {0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x48}},
    {uint32_t(kAddLock), {0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28}},
    {uint32_t(kAddUnlock), {0x48, 0x8B, 0x01, 0xFF, 0x49, 0x10, 0x75, 0x2A, 0x49, 0xB8, 0x00, 0x00}},
    {0x04AA146A, {0x48, 0x8B, 0x0D, 0x67, 0x17, 0xE8, 0x05, 0xE8, 0xDA, 0x38, 0x0A, 0xFC}},  // mov rcx,[kAddManager]; call kAddFind
    {0x03C04879, {0x48, 0x8D, 0x0D, 0x60, 0xFC, 0xEC, 0x06, 0x48, 0x83, 0xC4, 0x30, 0x5E}},  // lea rcx,[kAddMutex]
    {0x011FC939, {0x8B, 0x05, 0x41, 0x04, 0x94, 0x09, 0x89, 0x02, 0xC3, 0xCC, 0xCC, 0xCC}},  // mov eax,[kNoTransactionRva]
};

template<size_t N> bool supported(uint64_t base,const Sig (&expected)[N]) {
    for (const Sig& s : expected)
        if (memcmp(reinterpret_cast<const void*>(base+s.rva),s.b,sizeof s.b)!=0) return false;
    return true;
}
// LMB 0.8.1 spin_fixes replaces only the critical-section lock in
// the add table. Accept the loader's documented layout only if the
// destination belongs to the current LMB host. No code is written here.
static bool hostName(const wchar_t* path) {
    const wchar_t* name = wcsrchr(path,L'\\');
    name = name ? name+1 : path;
    return !_wcsicmp(name,L"larp-znver5.exe") || !_wcsicmp(name,L"larp.exe");
}
static bool readableCode(uintptr_t address, size_t length, DWORD kind, HMODULE module) {
    if (address<0x10000) return false;
    MEMORY_BASIC_INFORMATION info{};
    if (VirtualQuery(reinterpret_cast<const void*>(address),&info,sizeof info)!=sizeof info ||
        info.State!=MEM_COMMIT || info.Type!=kind ||
        (module && info.AllocationBase!=module) || info.Protect!=PAGE_EXECUTE_READ) return false;
    const auto start=reinterpret_cast<uintptr_t>(info.BaseAddress);
    return address>=start && info.RegionSize>=length && address-start<=info.RegionSize-length;
}
template<class Host>
bool isHostRelay(const uint8_t* relay, Host host) {
    constexpr uint8_t prefix[]={0xff,0x25,0,0,0,0};
    if (memcmp(relay,prefix,sizeof prefix)!=0) return false;
    uintptr_t target=0;
    memcpy(&target,relay+sizeof prefix,sizeof target);
    return host(target);
}
static bool lmbTarget(uintptr_t entry) {
    const HMODULE main=GetModuleHandleW(nullptr);
    wchar_t path[MAX_PATH]{};
    if (!main) return false;
    const auto n=GetModuleFileNameW(main,path,MAX_PATH);
    if (!n || n>=MAX_PATH || !hostName(path)) return false;
    auto host=[main](uintptr_t at){return readableCode(at,1,MEM_IMAGE,main);};
    if (host(entry)) return true;
    // Loader reach() can use one private read/execute relay page.
    return readableCode(entry,14,MEM_PRIVATE,nullptr) &&
           isHostRelay(reinterpret_cast<const uint8_t*>(entry),host);
}
template<class Host>
bool addCompatible(const Sig& sig, const uint8_t* bytes, uintptr_t addr, Host host, Booking& b) {
    if (memcmp(bytes,sig.b,sizeof sig.b)==0) return true;
    if (sig.rva!=kAddLock || bytes[0]!=0xe9) return false;
    for (size_t i=5;i<sizeof sig.b;++i) if (bytes[i]!=0xcc) return false;
    int32_t displacement=0;
    memcpy(&displacement,bytes+1,sizeof displacement);
    if (!host(addr+5+static_cast<uintptr_t>(static_cast<intptr_t>(displacement)))) return false;
    b.hostLock=1;
    return true;
}
static bool addSupported(uint64_t base,Booking& b) {
    uint32_t entry=0;
    for (const auto& sig : kAddSigs) {
        ++entry;
        const uintptr_t addr=base+sig.rva;
        if (!addCompatible(sig,reinterpret_cast<const uint8_t*>(addr),addr,lmbTarget,b)) {
            b.failedCheck=entry;
            return false;
        }
    }
    return true;
}
bool guardedPurse(uint64_t g_base, const Ped& who, Purse* out) {
    *out = Purse{};
    alignas(16) const Ped ref = who;
    __try {
        const uint64_t entity = reinterpret_cast<PedEntityFn>(g_base + kPedEntityRva)(&ref);
        if (!entity) return true;  // no entity: no purse (not a fault)
        const uint32_t handle = *reinterpret_cast<const uint32_t*>(entity + kPedHandleOff);
        if (!handle) return true;
        const uint64_t inv = reinterpret_cast<EntityFn>(g_base + kEntityFromHandleRva)(handle);
        if (!inv) return true;
        out->inventory = inv;
        out->id = *reinterpret_cast<const uint32_t*>(inv + 0x0C);
        out->storage = *reinterpret_cast<const uint64_t*>(inv + 0x10);
        out->query = *reinterpret_cast<const uint64_t*>(inv + kQueryOff);
        return true;
    } __except (EXCEPTION_EXECUTE_HANDLER) {
        *out = Purse{};
        return false;
    }
}
static uint64_t swapWords(uint64_t v) { return (v << 32) | (v >> 32); }

// The inventory view and the slot enumerator can differ in their word order.
// A slot descriptor is 56 bytes. Keep the whole live descriptor, not just its
// first 16 bytes, for the transaction constructor.
static bool fitsOwner(const uint64_t owner[2],const uint64_t parent[2]) {
    return (owner[0]==parent[0] && owner[1]==parent[1])
        || (owner[0]==swapWords(parent[0]) && owner[1]==swapWords(parent[1]));
}
static bool validSlots(const SlotList& slots) {
    return slots.data && slots.count<=slots.capacity && slots.count<=256
        && (slots.data!=slots.own || slots.count<=4);
}
constexpr uint32_t kMaxOwners=16;
// A full slot still identifies its owner. Multiple matching rows are allowed
// only when every one resolves to the same candidate index.
static int32_t selectOwner(const SlotList& slots,uint32_t slotType,
                           const uint64_t* pairs,uint32_t count) {
    if (!validSlots(slots) || !slotType || !pairs || !count || count>kMaxOwners) return -1;
    int32_t match=-1;
    for (uint32_t i=0;i<slots.count;++i) {
        const auto* slot=slots.data+i*kSlotSize;
        uint32_t id;
        memcpy(&id,slot+0x30,sizeof id);
        if (id!=slotType) continue;
        uint64_t owner[2];
        memcpy(owner,slot,sizeof owner);
        if (!(owner[0]|owner[1])) continue;
        for (uint32_t j=0;j<count;++j) {
            if (!fitsOwner(owner,pairs+2*j)) continue;
            const auto index=static_cast<int32_t>(j);
            if (match>=0 && match!=index) return -1;
            match=index;
        }
    }
    return match;
}
static int32_t queryOwner(uint64_t query,uint32_t slot,uint32_t part,
                          const uint64_t* pairs,uint32_t count,FindSlotsFn find,FreeFn release) {
    SlotList slots={};
    slots.capacity=4;
    slots.data=slots.own;
    int32_t result=-1;
    __try {
        if (find(query,part,1,&slots,nullptr,nullptr))
            result=selectOwner(slots,slot,pairs,count);
    } __finally {
        if (slots.data && slots.data!=slots.own) release(slots.data);
    }
    return result;
}
static int selectSlot(const SlotList& slots, const uint64_t parent[2],
                      uint32_t slotType, uint8_t copy[kSlotSize], Booking& report) {
    if (!validSlots(slots)) return -4;
    report.offered=slots.count;
    bool full=false;
    for (uint32_t i=0;i<slots.count;++i) {
        const auto* slot=slots.data+i*kSlotSize;
        uint64_t owner[2]; uint32_t id; int64_t fits;
        memcpy(owner,slot,sizeof owner);
        memcpy(&id,slot+0x30,4);
        memcpy(&fits,slot+0x20,8);
        if (id!=slotType || !fitsOwner(owner,parent)) continue;
        if (fits<=0) {full=true;continue;}
        memcpy(copy,slot,kSlotSize);
        return 0;
    }
    return full ? 6 : 5;
}
static int bySlot(uint64_t g_base, const Purse& p, uint32_t item,
                  const uint64_t parent[2],uint32_t slotId,Booking& report) {
    const uint32_t none=*reinterpret_cast<const uint32_t*>(g_base+kNoTransactionRva);
    uint32_t transaction=none;
    report.route=1;
    SlotList slots={};
    slots.capacity=4;
    slots.data=slots.own;
    alignas(16) uint8_t slotCopy[kSlotSize]={};
    int result=-4;
    __try {
        const bool found=reinterpret_cast<FindSlotsFn>(g_base+kFindSlotsRva)(
            p.query,item,1,&slots,nullptr,nullptr)!=0;
        result=found ? selectSlot(slots,parent,slotId,slotCopy,report) : 5;
    } __finally {
        if (slots.data && slots.data!=slots.own) reinterpret_cast<FreeFn>(g_base+kFreeRva)(slots.data);
    }
    if (result!=0) return result;
        uint64_t tx = reinterpret_cast<NewTransactionFn>(g_base + kNewTransactionRva)(p.query, kPayReason, 0, 0);
        if (!tx) return 2;
        alignas(16) uint8_t change[0x200] = {};
        alignas(16) uint8_t id[16];
        memcpy(id, reinterpret_cast<const void*>(g_base + kNoItemIdRva), 16);
        reinterpret_cast<MakeChangeFn>(g_base + kMakeChangeRva)(change, item, 1, slotCopy, slotId, 0, kPayReason, id, 0, 1);
        reinterpret_cast<AddChangeFn>(g_base + kAddChangeRva)(tx, change, 0);
        reinterpret_cast<FreeChangeFn>(g_base + kFreeChangeRva)(change);
        if (*reinterpret_cast<const uint32_t*>(tx + kTxChangesOff))
            reinterpret_cast<CommitFn>(g_base + kCommitRva)(p.query, &transaction, &tx);
        else
            (*reinterpret_cast<DeleteTransactionFn**>(tx))[3](tx, 1);
        report.tx=transaction;
        return transaction != none ? 0 : 3;
}
int guardedAddAt(uint64_t g_base,Booking& report,int invId, uint32_t item, const uint64_t parent[2], uint32_t slot, int quantity) {
    __try {
        void* const mutex = reinterpret_cast<void*>(g_base + kAddMutex);
        reinterpret_cast<void (*)(void*)>(g_base + kAddLock)(mutex);
        int r = 3;
        __try {
            void* const manager = *reinterpret_cast<void* const*>(g_base + kAddManager);
            void* const inventory = manager ? reinterpret_cast<void* (*)(void*, int)>(g_base + kAddFind)(manager, invId) : nullptr;
            if (!inventory) {
                r = -1;
            } else {
                AddRequestFields f;
                memcpy(f.parent, parent, 16);
                f.item = item;
                f.quantity = quantity;
                f.slot = slot;
                if (reinterpret_cast<bool (*)(uint32_t)>(g_base + kAddValidate)(f.reason)) {
                    alignas(16) uint8_t request[0x200] = {};
                    reinterpret_cast<void (*)(void*)>(g_base + kAddConstruct)(request);
                    reinterpret_cast<void (*)(const AddRequestFields*, void*)>(g_base + kAddFill)(&f, request);
                    reinterpret_cast<void (*)()>(g_base + kAddThread)();  // the layer's title thread context (idempotent)
                    const uint32_t none = *reinterpret_cast<const uint32_t*>(g_base + kNoTransactionRva);
                    uint32_t id = none;
                    reinterpret_cast<void (*)(void*, uint32_t*, const void*, bool)>(g_base + kAddSubmit)(inventory, &id, request, false);
                    reinterpret_cast<void (*)(void*)>(g_base + kAddDestroy)(request);
                    report.tx=id;
                    r = id == none ? 3 : 0;
                }
            }
        } __finally {
            reinterpret_cast<void (*)(void*)>(g_base + kAddUnlock)(mutex);
        }
        return r;
    } __except (EXCEPTION_EXECUTE_HANDLER) {
        return -4;
    }
}

// Keep routing separate so the full-slot and rejected cases can be exercised
// without calling into a running game. Never resubmit an accepted transaction.
template<class Normal,class Named>
int addPart(bool /*occupied*/,Booking& b,Normal normal,Named named) {
    const int first=normal();
    b.first=first;
    if (first==6 || first==3) {
        b.route=2;
        return named();
    }
    return first;
}
} // namespace
static bool buildMatches(uint64_t base) {
    uint32_t pe=0,stamp=0;
    memcpy(&pe,reinterpret_cast<const void*>(base+0x3C),4);
    if (pe<0x40 || pe>0x1000) return false;
    memcpy(&stamp,reinterpret_cast<const void*>(base+pe+8),4);
    return stamp==0x6AF783D4;
}
// Read-only disambiguation of candidate attachment bodies for one part.
extern "C" int32_t menyoo_fit_owner(uint64_t base,const uint64_t* ped,
    uint32_t slot,uint32_t part,const uint64_t* candidatePairs,uint32_t count) {
    if (!base || !ped || !slot || !part || !candidatePairs || !count || count>kMaxOwners) return -1;
    __try {
        if (!(ped[0]|ped[1]) || !buildMatches(base) || !supported(base,kCoreSigs)
            || !supported(base,kBankPaySigs)) return -1;
        const Ped who={{ped[0],ped[1]}};
        Purse p;
        if (!guardedPurse(base,who,&p) || !p.inventory || !p.storage || !p.query) return -1;
        if (!reinterpret_cast<ReadyFn>(base+kReadyRva)(p.id,p.storage)) return -1;
        return queryOwner(p.query,slot,part,candidatePairs,count,
            reinterpret_cast<FindSlotsFn>(base+kFindSlotsRva),reinterpret_cast<FreeFn>(base+kFreeRva));
    } __except(EXCEPTION_EXECUTE_HANDLER) {
        return -1;
    }
}
extern "C" void menyoo_fit_booking(uint64_t base,const uint64_t ped[2],uint32_t inventory,
    const uint64_t owner[2],uint32_t slot,uint32_t part,uint32_t occupied,Booking* out) {
    if (!out) return;
    *out=Booking{-1,0,0,0};
    if (!base || !ped || !(ped[0]|ped[1]) || !inventory || inventory==UINT32_MAX ||
        !owner || !(owner[0]|owner[1]) || !slot || !part) return;
    __try {
        if (!buildMatches(base) || !supported(base,kCoreSigs) || !supported(base,kBankPaySigs)) {out->code=-3;return;}
        const Ped who={{ped[0],ped[1]}};
        Purse p;
        if (!guardedPurse(base,who,&p) || !p.inventory || !p.storage || !p.query) return;
        if (!reinterpret_cast<ReadyFn>(base+kReadyRva)(p.id,p.storage)) {out->code=1;return;}
        out->code=addPart(occupied!=0,*out,[&]{
            return bySlot(base,p,part,owner,slot,*out);
        },[&]{
            if (!addSupported(base,*out)) return -3;
            return guardedAddAt(base,*out,static_cast<int>(inventory),part,owner,slot,1);
        });
    } __except(EXCEPTION_EXECUTE_HANDLER) {
        out->code=-4;
    }
}
