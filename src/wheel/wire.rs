//! Story locker requests on the existing VISE script fiber. The 1.0.2.1
//! layout is documented by ACDevkit/Kerosene in src/gun_locker.h (MIT,
//! see LICENSE-Kerosene). A request alone never proves that a transfer ran.
use super::super::{Api, Buf, Id};
use std::collections::BTreeMap;

const LOCKER_ACTION: u64 = 0xFC28595CA0088AF6;
const DRAW_GUID: u64 = 0xC2A86DC7ED046A01;
const IS_CARRIED: u64 = 0x2BD74AAD0D65E791;
const OWNED: u32 = 0x7A78C04D;

fn valid(id: Id) -> bool {
    id != [0; 2] && id != [u64::MAX; 2]
}

fn personal(inv: u32) -> bool {
    !matches!(inv, 0 | u32::MAX | 0xC0000006..=0xC0000008)
}

// The native consumes a block with a single embedded entry synchronously.
// The entry's GUID is at +0x0C, so use u32 lanes, never an aligned u64 read.
#[repr(C, align(16))]
struct Request {
    header: [u64; 8],
    entry: [u32; 16],
}
const _: () = assert!(std::mem::offset_of!(Request, entry) == 0x40);

pub(super) fn request(a: &Api, ped: Id, inv: u32, gun: Id, take_out: bool) {
    if !valid(ped) || !valid(gun) || !personal(inv) {
        return;
    }
    let mut block = Request {
        header: [0; 8],
        entry: [0; 16],
    };
    block.header[1] = 1; // count
    block.header[2] = 8; // native stride, in bytes
    block.entry[2] = inv;
    for (pair, cell) in block.entry[3..7].chunks_exact_mut(2).zip(gun) {
        pair[0] = cell as u32;
        pair[1] = (cell >> 32) as u32;
    }
    block.entry[7] = if take_out { 2 } else { 1 };
    block.entry[9] = u32::MAX; // no linked swap
    block.header[5] = block.entry.as_mut_ptr() as u64;
    // Both the player and the empty vehicle handle occupy two VM cells.
    let ptr = std::ptr::addr_of_mut!(block) as u64;
    a.invoke(LOCKER_ACTION, &[ped[0], ped[1], 0, 0, ptr]);
}

pub(super) fn draw(a: &Api, ped: Id, gun: Id) {
    if valid(ped) && valid(gun) {
        let mut id = Buf::guid(gun);
        a.invoke(DRAW_GUID, &[ped[0], ped[1], id.ptr(), 1, 0, 0, 0, 0]);
    }
}

pub(super) fn carried(a: &Api, ped: Id, hash: u32) -> Option<bool> {
    if !valid(ped) || hash == 0 {
        return None;
    }
    match a.checked(IS_CARRIED, &[ped[0], ped[1], u64::from(hash)])? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Part {
    parent: Id,
    hash: u32,
    slot: u32,
    fitted: bool,
}

// Root ownership is stable. Only the carried flag of the gun itself can
// change. Include inactive attachments and their parents in the comparison.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Parts {
    inv: u32,
    locker: Id,
    gun: Id,
    hash: u32,
    tree: BTreeMap<Id, Part>,
}
impl Parts {
    pub(super) fn len(&self) -> usize {
        self.tree.len()
    }

    #[cfg(test)]
    pub(super) fn fixture(n: u32) -> Self {
        let gun = [1, 2];
        let mut tree = BTreeMap::new();
        for i in 0..n {
            tree.insert(
                [3, u64::from(i)],
                Part {
                    parent: gun,
                    hash: i + 1,
                    slot: i + 1,
                    fitted: true,
                },
            );
        }
        Self {
            inv: 1,
            locker: [7, 8],
            gun,
            hash: 11,
            tree,
        }
    }
}

const MAX_PARTS: usize = 192;
const MAX_DEPTH: usize = 8;

pub(super) fn parts(a: &Api, inv: u32, locker: Id, gun: Id, hash: u32) -> Option<Parts> {
    if !personal(inv) || !valid(locker) || !valid(gun) || locker == gun || hash == 0 {
        return None;
    }
    let root = || {
        let record = a.record(u64::from(inv), gun).ok()?;
        let item = record.item().ok()?;
        (record.parent() == locker && item.hash == hash && item.slot == OWNED).then_some(item)
    };
    let weapon = root()?;
    let mut tree = BTreeMap::new();
    let mut pending = vec![(weapon, 0)];
    while let Some((parent, depth)) = pending.pop() {
        if depth >= MAX_DEPTH || parent.kids as usize > MAX_PARTS - tree.len() {
            return None;
        }
        // Api::child checks the returned parent. Api::children would merge
        // duplicates, which could conceal an incomplete snapshot.
        for index in 0..parent.kids {
            let child = a.child(u64::from(inv), parent.id, index).ok()?;
            if !valid(child.id) || child.id == gun || child.id == locker || child.hash == 0 {
                return None;
            }
            let part = Part {
                parent: parent.id,
                hash: child.hash,
                slot: child.slot,
                fitted: child.on,
            };
            if tree.insert(child.id, part).is_some() {
                return None;
            }
            if child.kids > 0 {
                pending.push((child, depth + 1));
            }
        }
    }
    if root()?.kids != weapon.kids {
        return None;
    }
    Some(Parts {
        inv,
        locker,
        gun,
        hash,
        tree,
    })
}

#[cfg(test)]
mod tests {
    use super::super::super::Item;
    use super::*;

    const PED: Id = [0x9876543211234567, 0xfedcba9876543210];
    const LOCKER: Id = [0x1234567887654321, 0x0abcdeffedcba012];
    const GUN: Id = [0x1234000056780001, 0x9abc0002def00003];
    const INV: u32 = 0x92345678;
    const HASH: u32 = 0xf6f083a9;

    #[derive(Default)]
    struct Mock {
        op: u64,
        args: Vec<u64>,
        requests: Vec<[u32; 32]>,
        drawn: Vec<Id>,
        carry: Option<bool>,
        rows: Vec<(Id, Item)>,
        unexpected: bool,
    }
    thread_local! {
        static MOCK: std::cell::RefCell<Mock> = Default::default();
    }
    extern "C" fn init(op: u64) {
        MOCK.with_borrow_mut(|m| {
            m.op = op;
            m.args.clear();
        });
    }
    extern "C" fn push(arg: u64) {
        MOCK.with_borrow_mut(|m| m.args.push(arg));
    }
    extern "C" fn call() -> *const u64 {
        MOCK.with_borrow_mut(|m| {
            let args = &m.args;
            match m.op {
                LOCKER_ACTION
                    if args.len() == 5
                        && args[..2] == PED
                        && args[2..4] == [0, 0]
                        && args[4] != 0
                        && args[4] % 16 == 0 =>
                {
                    // Inspect bytes while the caller's stack frame is live.
                    let mut raw = unsafe { (args[4] as *const [u32; 32]).read_unaligned() };
                    if u64::from(raw[10]) | (u64::from(raw[11]) << 32) != args[4] + 64 {
                        m.unexpected = true;
                    }
                    raw[10..12].fill(0);
                    m.requests.push(raw);
                }
                DRAW_GUID
                    if args.len() == 8
                        && args[..2] == PED
                        && args[2] != 0
                        && args[2] % 16 == 0
                        && args[3..] == [1, 0, 0, 0, 0] =>
                {
                    m.drawn
                        .push(unsafe { (args[2] as *const Id).read_unaligned() });
                }
                IS_CARRIED if args.as_slice() == [PED[0], PED[1], u64::from(HASH)] => {
                    return match m.carry {
                        Some(true) => &1u64,
                        Some(false) => &0u64,
                        None => std::ptr::null(),
                    };
                }
                0x3B546F7668FF1710 | 0xD4C7C4BB3265B7A0
                    if args.len() == 4 && args[0] == u64::from(INV) && args[1] != 0 =>
                {
                    let id = unsafe { (args[1] as *const Id).read_unaligned() };
                    let (row, out) = if m.op == 0x3B546F7668FF1710 {
                        (m.rows.iter().find(|(_, item)| item.id == id), args[2])
                    } else {
                        (
                            m.rows
                                .iter()
                                .filter(|(p, _)| *p == id)
                                .nth(args[2] as usize),
                            args[3],
                        )
                    };
                    let Some((parent, item)) = row else {
                        return &0u64;
                    };
                    if out == 0 {
                        m.unexpected = true;
                        return &0u64;
                    }
                    let w = unsafe { std::slice::from_raw_parts_mut(out as *mut u32, 15) };
                    for (i, &cell) in item.id.iter().chain(parent).enumerate() {
                        let k = [0, 2, 5, 7][i];
                        w[k] = cell as u32;
                        w[k + 1] = (cell >> 32) as u32;
                    }
                    w[4] = item.hash;
                    w[9] = item.slot;
                    w[10] = u32::from(item.on);
                    w[14] = item.kids;
                }
                _ => m.unexpected = true,
            }
            &1u64 as *const u64
        })
    }
    extern "C" fn wait(_: u32) {
        MOCK.with_borrow_mut(|m| m.unexpected = true);
    }
    extern "C" fn register(_: usize, _: extern "C" fn()) {}
    fn api() -> Api {
        MOCK.with_borrow_mut(|m| *m = Mock::default());
        Api {
            init,
            push,
            call,
            wait,
            register,
            module: 1,
        }
    }

    #[test]
    fn locker_payload_has_both_entity_cells_and_unmodified_guid() {
        let a = api();
        for inv in [0, u32::MAX, 0xc0000006, 0xc0000007, 0xc0000008] {
            request(&a, PED, inv, GUN, false);
        }
        request(&a, PED, INV, [0; 2], true);
        request(&a, PED, INV, GUN, false);
        request(&a, PED, INV, GUN, true);
        draw(&a, PED, GUN);
        for state in [None, Some(false), Some(true)] {
            MOCK.with_borrow_mut(|m| m.carry = state);
            assert_eq!(carried(&a, PED, HASH), state);
        }
        MOCK.with_borrow(|m| {
            assert!(!m.unexpected);
            assert_eq!(m.drawn, [GUN]);
            assert_eq!(m.requests.len(), 2);
            for (i, request) in m.requests.iter().enumerate() {
                let mut expected = [0u32; 32];
                expected[2] = 1;
                expected[4] = 8;
                expected[18..23]
                    .copy_from_slice(&[INV, 0x56780001, 0x12340000, 0xdef00003, 0x9abc0002]);
                expected[23] = i as u32 + 1;
                expected[25] = u32::MAX;
                assert_eq!(*request, expected);
            }
        });
    }

    fn kit() -> Vec<(Id, Item)> {
        vec![
            (
                LOCKER,
                Item {
                    id: GUN,
                    hash: HASH,
                    slot: OWNED,
                    on: false,
                    kids: 1,
                },
            ),
            (
                GUN,
                Item {
                    id: [2, 22],
                    hash: 20,
                    slot: 200,
                    on: true,
                    kids: 2,
                },
            ),
            (
                [2, 22],
                Item {
                    id: [3, 33],
                    hash: 0x5af60acd,
                    slot: 0xf169c2c6,
                    on: true,
                    kids: 0,
                },
            ),
            (
                [2, 22],
                Item {
                    id: [4, 44],
                    hash: 40,
                    slot: 400,
                    on: false,
                    kids: 1,
                },
            ),
            (
                [4, 44],
                Item {
                    id: [5, 55],
                    hash: 50,
                    slot: 500,
                    on: true,
                    kids: 0,
                },
            ),
        ]
    }
    fn read(a: &Api, rows: Vec<(Id, Item)>) -> Option<Parts> {
        MOCK.with_borrow_mut(|m| m.rows = rows);
        let got = parts(a, INV, LOCKER, GUN, HASH);
        MOCK.with_borrow(|m| {
            assert!(!m.unexpected && m.requests.is_empty() && m.drawn.is_empty());
        });
        got
    }
    #[test]
    fn nested_snapshot_allows_reordering_but_detects_changes_to_each_attachment() {
        let a = api();
        let before = read(&a, kit()).unwrap();
        assert_eq!(before.len(), 4);
        let mut rows = kit();
        rows[0].1.on = true;
        rows.reverse();
        assert_eq!(before, read(&a, rows).unwrap());
        for change in 0..6 {
            let mut rows = kit();
            match change {
                0 => rows[2].1.id[1] += 1,
                1 => rows[2].1.on = false,
                2 => rows[2].1.slot += 1,
                3 => rows[4].1.hash += 1,
                4 => {
                    rows[4].0 = [2, 22];
                    rows[1].1.kids += 1;
                    rows[3].1.kids -= 1;
                }
                _ => {
                    rows.pop();
                    rows[3].1.kids -= 1;
                }
            }
            assert_ne!(before, read(&a, rows).unwrap());
        }
    }

    #[test]
    fn reject_unowned_incomplete_ambiguous_or_unbounded_trees() {
        let a = api();
        for fault in 0..10 {
            let mut rows = kit();
            match fault {
                0 => rows[0].0[1] += 1,
                1 => rows[0].1.slot = 0x1D2757A5,
                2 => rows[0].1.hash += 1,
                3 => rows[0].1.slot = 0xB0D77466,
                4 => rows[4].1.id = GUN,
                5 => rows[2].1.id = [4, 44],
                6 => rows[3].1.kids += 1,
                7 => rows[0].1.kids = MAX_PARTS as u32 + 1,
                8 => rows[4].1.id = [0; 2],
                _ => {
                    rows.truncate(1);
                    let mut parent = GUN;
                    for i in 1..=MAX_DEPTH + 1 {
                        let id = [i as u64, 200];
                        rows.push((
                            parent,
                            Item {
                                id,
                                hash: 1,
                                slot: 1,
                                on: true,
                                kids: 1,
                            },
                        ));
                        parent = id;
                    }
                }
            }
            assert_eq!(read(&a, rows), None, "fault {fault}");
        }
    }
}
