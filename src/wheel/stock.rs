//! Initialize only a freshly granted locker GUID, never an existing weapon.
//! The grant transaction proves that this GUID did not exist before the grant.
//! ACDevkit/Kerosene weaponmods.cpp wholeNew and gun_base.h (MIT, see
//! LICENSE-Kerosene). A successful booking is not a fitted part.
use super::super::{Fit, book_part};
use super::variant_fit::{Tree, tree};
use super::*;

const UNSUPPORTED: &str = "No stock parts data";
const PENDING: &str = "Weapon stored · Stock parts unconfirmed";
const REJECTED: &str = "Weapon stored · Stock parts rejected";

#[derive(Clone, Copy)]
struct Spec {
    root: u32,
    body: u32,
    parts: &'static [(u32, u32)],
}

// 1.0.2.1 weapon_mods_catalog.inc, intersected with models::HASHES.
// For each non-finish slot, use the first part with flags & 1, in catalog
// order. This includes fixed parts omitted from the manual workbench.
#[rustfmt::skip]
fn spec(hash: u32) -> Option<Spec> {
    let (root, body, parts): (u32,u32,&'static [(u32,u32)]) = match hash {
        0x63701876 => (0x5EA59A44, 0x3CA840BD, &[(0x907F4F9E, 0x5BEE4058), (0xA0372EEC, 0x49EEA88B), (0x2C3AF0A6, 0x9B92B564), (0xC2ECD281, 0xA500EB8E), (0xC5B5BC6F, 0x08AC41C7), (0x9F76B69D, 0xC08D9253), (0xF14EB819, 0xF1EEF8F5)]), // Duke 1922
        0x29EB8AE0 => (0xE21F83C8, 0xF953C2DB, &[(0xFE360A25, 0x138EECE5), (0x098627D6, 0xFDD6DB0F), (0xC2CE5BCB, 0x896CEA4D), (0x59BEEB31, 0x2C987931), (0x09195D59, 0x9FADA6FD)]), // Kalinga .50
        0x362C337E => (0x8FC3C407, 0xC4EEF685, &[(0x741525AB, 0x505E4B62), (0xADD6759E, 0x2AE4A682), (0xE5120B4E, 0xEE48726A), (0xFCD39FE0, 0x629F205A), (0x155872EB, 0x3C7FCAB1), (0x747EB7EB, 0x67D95084), (0xD819B52F, 0x8E5FDF83)]), // Girardi ES9
        0xB46F4EFE => (0x8DD79903, 0xDA862409, &[(0x741525AB, 0x505E4B62), (0xE5120B4E, 0xEE48726A), (0xFCD39FE0, 0x629F205A), (0x155872EB, 0x5F5BC59F), (0x386173CC, 0x9377E92E), (0x747EB7EB, 0x67D95084), (0xD819B52F, 0x8E5FDF83)]), // Girardi ES18
        0x5875B5DC => (0xBE0CA251, 0x8926A49B, &[(0xB580DDAB, 0x1F1E807F), (0xCFE1986B, 0xFD17E8EA), (0xA22589B9, 0x3BFF743D), (0xD1A2BAF4, 0x82896332), (0xAC2FA8CB, 0x2C5F7133), (0x0A8F7D14, 0x5FF0D82F)]), // Klose K17
        0x58A6DAA2 => (0x7E3A4EBE, 0xC8A93DDC, &[(0xB580DDAB, 0x1F1E807F), (0xCFE1986B, 0xFD17E8EA), (0xA22589B9, 0x3BFF743D), (0xB5BAC46E, 0x14A423CE), (0xAC2FA8CB, 0x2C5F7133), (0x0A8F7D14, 0x5FF0D82F)]), // Klose K17 MCD
        0x9FCAD864 => (0x8F9ED57C, 0xB20F551E, &[(0x7337715E, 0xAEFA0506), (0x835411AC, 0x4B27E3B3), (0x567AB941, 0x54B980CF), (0x4A23A3B0, 0xBA33C783), (0x73104416, 0x1F865C42)]), // Schlamm DRX
        0xA0F6D6A7 => (0xF9C2DF2E, 0xB4728725, &[(0xD2D947AE, 0xA73204B2), (0xC771068F, 0x007CC8A4), (0x9649F2DF, 0x2D2BE48E), (0x8A374CC4, 0xFA32DEC2), (0xD2F8CC54, 0x2367DC88), (0xE4698365, 0x6A89A4D9)]), // Nipper .38
        0x63900E61 => (0x31F89F84, 0xBCD9891E, &[(0xAC694091, 0xDB385B42), (0x9B4AC63A, 0x2337EDD4), (0x42FF17F1, 0x6F9BD0BC)]), // Mustang .357
        0xB0942FB7 => (0x27608C92, 0x7DDB40FE, &[(0x68CE64DA, 0x33369E6D), (0xB54315C0, 0xDBEF5706), (0xE95FF760, 0x98063D05), (0x2BE9C133, 0x7345A6A8)]), // H&L .38
        0x796A1F2A => (0xCCDA8282, 0x0C7ED785, &[(0xF7FBD35C, 0x3F69A34E), (0x547C6158, 0xE9B2CF80)]), // H&L Morgan
        0xA96D4140 => (0x2522B031, 0xD964B0E1, &[(0xB7349D3B, 0x91A7607C), (0x8504D67A, 0x464AC00A)]), // Akulus
        0x40C2BFB8 => (0xA87EA342, 0xA286D3BA, &[(0xD0A57453, 0x58B67D62), (0xD243D714, 0xB299B8B0), (0x11FF9864, 0x64A178F1)]), // WCR1
        0x78F78BAD => (0x240E43D6, 0xBD4CC99D, &[(0x0685733C, 0x4FCD4837), (0x2B99CEE9, 0x52B9BAA4), (0x126D51DC, 0x01CE1635), (0xA57AA164, 0xFB877597), (0x6CB52305, 0xFD54E5A5), (0x11DF8310, 0x76C78D85), (0x611CBAF9, 0x6C3BD892)]), // PD-90
        0x5EA6E528 => (0x7FD4B26A, 0xE3124708, &[(0x369F6322, 0xFA88DB8A), (0x017AB80B, 0xE7C6E159), (0x30CF1788, 0x242BE9F9), (0x69B0600C, 0x8B1FC4EC)]), // BZI Vatra
        0x3B209582 => (0x7AC9B65D, 0x75C8891D, &[(0x943031FA, 0x998F165B), (0x38D5CDEF, 0x545A541E), (0xBCA99C60, 0x297672F9)]), // Deever Tech DSG
        0x42A2194A => (0xDA649DB4, 0x22B49BD0, &[(0x55F8E085, 0x644E96CB), (0x361267D8, 0x714B5153), (0x0A2FBFBF, 0x3CFF68A3)]), // DW-9
        0x9B877501 => (0xA67D2C84, 0x7CBC35A1, &[(0x04F5E469, 0x4E61A277), (0x94371C67, 0x2457D75E), (0x9ED73A92, 0xFA3C2134), (0x019D465D, 0xB1907884), (0x8E2A190E, 0x899B9E02)]), // VF5
        0xEDDA1BF8 => (0xB548F796, 0x7D2C4648, &[(0x04F5E469, 0x4E61A277), (0x15336AB2, 0xE8F5609A), (0x9ED73A92, 0xFA3C2134), (0x8BC7F872, 0xDEEA4961), (0x8E2A190E, 0x899B9E02)]), // VF5C
        0x241C85A2 => (0xFE5D2084, 0xD01BFE8C, &[(0xBDD96FBD, 0x9B4BD939), (0x6A73547B, 0x12706346), (0x453E6ECD, 0x136B939B), (0xF3BE9DAB, 0x1878BE48)]), // W-10
        0x817F229B => (0x9AABA63A, 0x37997652, &[(0xAEF16385, 0x49162828), (0x838CABCE, 0x489B0DE0), (0x397D4A02, 0xF88A2D13)]), // Type 9
        0xD20C3144 => (0xCE7B3DBB, 0x6B9F99FB, &[(0x866A777A, 0x3ADA1B5B), (0xC61BF458, 0xE491431A), (0x4469D777, 0xC9D3CE77), (0x9592A4EF, 0x02B6274C), (0x101FE2BE, 0xBEFBA407), (0x8F2BFA46, 0xFB5EE0D6), (0xD7E3F96B, 0x472885B2)]), // FRA
        0x298D4E30 => (0x57D30765, 0xCA5732BE, &[(0xD63DF56E, 0x276D19EB), (0x19164E97, 0xBFFA971C), (0x15CEBAD3, 0xD4AFB193), (0x0B2C9AD2, 0x87B76FAD), (0xDFC84584, 0x2B2BF784), (0x9D37D1A6, 0x9BA8A4F5), (0x8B1087B1, 0x39C3A142), (0xA6768E58, 0x456F700D), (0xEEFA72F4, 0xD56C1F76)]), // Duke 556
        0x1CDD313E => (0xA4DBD8CA, 0xF1ED4101, &[(0xFB42D686, 0xB7AF74ED), (0x94E13DB5, 0x13229DD1), (0x37CCA895, 0x3B3EB55D), (0x59B77B43, 0x39DDC11D), (0xDBD3CA8F, 0x858771E4), (0x480546E9, 0x70092165), (0xD0C15A3B, 0x7549AB39), (0xB89AF8B2, 0xD197DFD3)]), // Heathen
        0x01B42DD9 => (0x20CBEDC5, 0x7B0B69C1, &[(0xB422CFEC, 0xE4F12915), (0xA06E8236, 0xD34CB9CA), (0xA0FF9C8C, 0xFDA206A2), (0x5630957F, 0x30E2574A)]), // Kozlov Hind
        0x5DD5E66D => (0x055BAF0C, 0x74890579, &[(0xFA402287, 0xAAED2F06), (0xB422CFEC, 0xD12ABBB8), (0xE235AC22, 0x021FACA8), (0x2015FC8A, 0xA3C8248D), (0xA06E8236, 0x8C30AB93), (0x39ADFA62, 0x68F95D4F), (0x86E3A25B, 0xA6845D23), (0x5630957F, 0x30E2574A)]), // KZ-59
        0xB371B958 => (0x28C55020, 0x5C7B1989, &[(0xBD53ED9A, 0x9B083A9C), (0xFC830A40, 0xE7BE1115), (0xEFF157AB, 0xCFCD58D8), (0x07EF6CF5, 0x98AE8990), (0xFF1A8F7C, 0x57FB9924), (0xEB26E538, 0xEA18E520), (0xF7E63D5E, 0x4A0639B1)]), // VF-G1
        0xE685E32F => (0x96FAC192, 0xB5704D02, &[(0x9C36260F, 0xEC3EDF2A), (0xF81C2155, 0xFEF2B284), (0xBB4493FA, 0xF51C614F), (0x39016E3E, 0xA563F4ED), (0x637963D4, 0xB3EB9A47), (0x932F7752, 0x4894C49F), (0xAE14354A, 0x4F824592)]), // H&L Mediator
        0xACBF3E81 => (0x79EACD20, 0x388F0B4F, &[(0x03D6567C, 0xFF4DF941), (0x130043F4, 0x18CFE777), (0xF24CEFBB, 0x68A0EF81), (0xE1A080E9, 0x23BE111D), (0x14E01E0C, 0xE060BE6E)]), // M306
        0xCF339C0D => (0x15CAB0CF, 0x14212680, &[(0x03D6567C, 0xFF4DF941), (0xE1A080E9, 0x23BE111D)]), // M306 TMR
        0x77080F3E => (0x6AFFFCD6, 0x7334BA7D, &[(0x10E9A31D, 0x70CB9AF5), (0x16BCD734, 0xE6285436), (0x72981EDB, 0x8897B326), (0x25FAD758, 0xD083DFC2)]), // W-14
        0x5694B416 => (0xCC276EE2, 0xCE281F65, &[(0x373E2346, 0xC012F70D), (0x3D7CE30B, 0x470B460A), (0x62DF0D38, 0xBFE5B607)]), // W-22
        0x73C0E6BD => (0x04603BFB, 0x33A00291, &[(0xF54B0E11, 0xD1F4B261), (0x7BED779F, 0xC0C11257), (0x8DC06053, 0xA657BDAF), (0x30472525, 0x9102221D)]), // Gorse 425
        0xF238661C => (0x8840974A, 0x5E3316E5, &[(0xC52DA6A6, 0xC470AE9D), (0xF54B0E11, 0xD1F4B261), (0x7BED779F, 0xC0C11257), (0x13B596CF, 0x07CA98B8), (0x8DC06053, 0xA657BDAF), (0xDAE7139A, 0xFB6607A7)]), // Moreland 850
        0x2E40179C => (0x8272885D, 0xAFC4AB95, &[(0x7D6DC864, 0x9A6A41BF), (0x456C2F82, 0xB139CA1C), (0x08666F6B, 0x133F2640), (0x5A55E8E9, 0x253E19B9), (0x700DE90D, 0xFAAB9E05)]), // AZ1200
        0xA4C51AAE => (0x2026EBBB, 0x4BCA61CF, &[(0xE5CAC313, 0xD964E748), (0xA58ED36F, 0xB82AF9A0), (0xF1A766E4, 0xBE1CE184)]), // Super400
        0x218CBD7D => (0x36F489AD, 0x14D0F57D, &[(0x456C2F82, 0xB139CA1C), (0x08666F6B, 0x133F2640), (0x5A55E8E9, 0x253E19B9), (0x760574E6, 0x22A082D6)]), // Verro
        0x8A47693C => (0x6D6A06CF, 0xD4CA8A71, &[(0x7BDAA6D8, 0x74567EBF)]), // Comshot 12
        0x62315124 => (0x55C29E75, 0xE0A915AD, &[(0x7C007222, 0xF19AFA3A), (0xECFAB70E, 0xC38AF2B1), (0x1A4FA682, 0x1E3588D9), (0x97AEF7D1, 0xA082F909), (0x3A0220BC, 0x1FA0DF46), (0x23B49915, 0xD2E3FFEC), (0x97848529, 0x83105DA7)]), // KVGA-12
        0x6EE185AC => (0x9F690BD6, 0x20E33E89, &[(0x7D657720, 0x00C691A4), (0xA8CEF847, 0x3B9E8AEE), (0x904B2244, 0x939011A3)]), // MK Longshot
        0xDD26FA33 => (0xAB6E01BD, 0x6264C1DF, &[(0x962C3979, 0xD0095C5C), (0x7D657720, 0x00C691A4)]), // MK Shortstraw
        0x3A7F4DE1 => (0xF21BD861, 0xE05085EC, &[(0x6CCF0699, 0xFD7F40E7), (0xF9B1712A, 0x45D2DDA5), (0xBC3A3488, 0x69E99EBB)]), // Drifter
        0xF6A49C8C => (0xB0516924, 0xD9140C1B, &[]), // Hobo
        0xF6F083A9 => (0x3339B2CD, 0x8B6E8985, &[(0xF169C2C6, 0x449BB9D2), (0x7DEBEF7D, 0x517353FC)]), // FF-50
        0x2F824957 => (0xA09E1E6F, 0xA10AB209, &[(0xCBB11597, 0x917CB083), (0x100CB60C, 0x41559EC9), (0x56270167, 0xDC1E3E4B)]), // FF-SR
        0x13A8DC79 => (0x6A05D6BC, 0xD7979509, &[(0x1FAD91BB, 0x47E8B229), (0x1360B058, 0xC9A22553), (0x1FBDD9E9, 0x6A28ED32), (0x7DC15439, 0xEAC8528E), (0x5C17DA18, 0x3968C3FA)]), // Laird 350
        0x3DB03763 => (0xE6700882, 0xCF5303F3, &[(0x17E5A82D, 0xAEEEB143), (0x508DDB81, 0x5DBF1DB8), (0xB15A34AD, 0xDFB3D1E8), (0x65C4047B, 0x0CDF0A9F), (0x4760BDA4, 0xF3419D2E)]), // SM-69
        0xC4E9D4ED => (0xE865FAB8, 0x11E019AA, &[(0x17E5A82D, 0xAEEEB143), (0x1C2A61E1, 0xA18BC3B1), (0x65C4047B, 0x0CDF0A9F)]), // SMS-01
        0xD1882243 => (0x1783A519, 0x25A22ED2, &[(0x893952CC, 0x4A54C2BB), (0x5BF461BD, 0xD24B3AA5), (0x23670BAE, 0xC0BDD838), (0x5A2D7964, 0x7BFD7EB5)]), // M350
        0xF2FB85F4 => (0x44FDAD6B, 0xA1BF5C2B, &[]), // LMG 6
        0x7115D13A => (0xDB6F4FA0, 0x8A61AC9B, &[]), // GLR40
        0x1FEF3CBD => (0xD0685340, 0xBA673DE7, &[]), // H-AT
        0x9A605B86 => (0x6DB9C4EE, 0x28DBDBE2, &[(0x69CE2ADD, 0x022B6EE0), (0x43062157, 0xC16D5888), (0x499D1B91, 0x9A68249D)]), // Boomer
        _ => return None,
    };
    Some(Spec { root, body, parts })
}

// All variant and grant paths must resolve the same assembly, even on
// models with no configurable child parts. The root goes on the weapon,
// while ordinary attachments go on the standard body inside that root.
pub(super) fn base_fit(hash: u32) -> Option<Fit> {
    let model = spec(hash)?;
    Some(Fit {
        gun: hash,
        part: model.body,
        slot: model.root,
        root: model.root,
        body: model.body,
    })
}

pub(super) fn supported(hash: u32) -> bool {
    spec(hash).is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Wait,
    Add(Id, Fit),
    Equip(Id, Id, Fit),
    Done,
}

#[derive(Copy, Clone)]
struct Pending {
    owner: Id,
    fit: Fit,
    since: u64,
    // An inactive, newly arrived child may receive one equip request.
    equipped: Option<Id>,
}

#[derive(Default)]
pub(super) struct Stock {
    bound: Option<(u64, Owner, Gun)>,
    started: Option<u64>,
    next: u64,
    seen: Option<(Tree, u64)>,
    pending: Option<Pending>,
    filling: bool,
    retries: u8,
    closed: bool,
}

impl Stock {
    fn check(&mut self, base: u64, o: Owner, gun: Gun, now: u64) -> ResultW<bool> {
        let key = (base, o, gun);
        if self.closed
            || base <= 0x10000
            || !legal(o.inv)
            || !valid_id(o.ped)
            || !valid_id(o.locker)
            || !valid_id(gun.id)
            || gun.id == o.locker
            || gun.worn
            || !matches!(gun.class, 1 | 2)
            || *self.bound.get_or_insert(key) != key
        {
            return Err(CHANGED);
        }
        if !supported(gun.hash) {
            return Err(UNSUPPORTED);
        }
        let start = *self.started.get_or_insert(now);
        if now < start || now - start >= 10_000 {
            return Err(PENDING);
        }
        if now < self.next {
            return Ok(false);
        }
        self.next = now.saturating_add(60);
        Ok(true)
    }

    fn add(&mut self, gun: Gun, owner: Id, slot: u32, part: u32, model: Spec, now: u64) -> Step {
        let fit = Fit {
            gun: gun.hash,
            part,
            slot,
            root: model.root,
            body: model.body,
        };
        self.pending = Some(Pending {
            owner,
            fit,
            since: now,
            equipped: None,
        });
        Step::Add(owner, fit)
    }

    fn receipt(&mut self, code: i32, now: u64) -> ResultW<()> {
        match code {
            0 => {
                self.retries = 0;
                let req = self.pending.ok_or(MISMATCH)?;
                if req.fit.slot != req.fit.root {
                    self.filling = true;
                }
            }
            // The adapter returns 1 only at its readiness check before
            // opening a transaction. Never resubmit an accepted request.
            1 if self.retries < 3 => {
                self.pending = None;
                self.retries += 1;
                self.next = now.saturating_add(150);
            }
            _ => return Err(REJECTED),
        }
        Ok(())
    }

    fn plan(&mut self, gun: Gun, rows: Tree, now: u64) -> ResultW<Step> {
        let model = spec(gun.hash).ok_or(UNSUPPORTED)?;
        // Pin every GUID, including inactive children. While the game's
        // own assembly is settling it may fit a child between two reads.
        // This merely restarts the observation interval. Never request
        // equip on such a child, or tolerate a change during a transaction.
        if let Some((before, _)) = &self.seen
            && before.iter().any(|(id, &node)| {
                let Some(&current) = rows.get(id) else {
                    return true;
                };
                let mut expected = node;
                if !self.filling && self.pending.is_none() && !node.on {
                    expected.on = current.on;
                }
                current != expected
            })
        {
            return Err(MISMATCH);
        }
        if let Some(p) = &mut self.pending {
            if now.saturating_sub(p.since) >= 2500 {
                return Err(PENDING);
            }
            let mut matching = rows
                .iter()
                .filter(|(_, n)| n.parent == p.owner && n.slot == p.fit.slot);
            let Some((&id, n)) = matching.next() else {
                return if p.equipped.is_none() {
                    Ok(Step::Wait)
                } else {
                    Err(CHANGED)
                };
            };
            if matching.next().is_some()
                || n.hash != p.fit.part
                || p.equipped.is_some_and(|expected| id != expected)
                || self
                    .seen
                    .as_ref()
                    .is_none_or(|(before, _)| before.contains_key(&id))
            {
                return Err(MISMATCH);
            }
            if !n.on {
                if p.equipped.is_some() {
                    return Ok(Step::Wait);
                }
                p.equipped = Some(id);
                return Ok(Step::Equip(id, p.owner, p.fit));
            }
            self.pending = None;
            self.seen = Some((rows, now));
            return Ok(Step::Wait);
        }

        // Let the game's own setup settle initially and after adding the body.
        // Re-read the entire tree again after the last confirmed child.
        let Some((before, since)) = &self.seen else {
            self.seen = Some((rows, now));
            return Ok(Step::Wait);
        };
        if before != &rows {
            self.seen = Some((rows, now));
            return Ok(Step::Wait);
        }
        let settle = if self.filling { 60 } else { 180 };
        if now.saturating_sub(*since) < settle {
            return Ok(Step::Wait);
        }

        // An inactive or unknown root occupies its slot too. A KZ-59
        // may arrive with more than one record there. Never clear one.
        let mut roots = rows
            .iter()
            .filter(|(_, n)| n.parent == gun.id && n.slot == model.root)
            .peekable();
        if roots.peek().is_none() {
            if self.filling || rows.values().any(|n| n.hash == model.body) {
                return Err(MISMATCH);
            }
            return Ok(self.add(gun, gun.id, model.root, model.body, model, now));
        }
        let mut standard = roots.filter(|(_, n)| n.hash == model.body);
        let Some((&body, node)) = standard.next() else {
            return Err(PENDING);
        };
        if !node.on || standard.next().is_some() {
            return Err(MISMATCH);
        }
        // As in wholeNew, even one nested record anywhere in the initial
        // assembly means the game already supplied a setup. Leave it intact.
        if !self.filling && rows.values().any(|n| n.parent != gun.id) {
            return Ok(Step::Done);
        }
        for &(slot, part) in model.parts {
            let mut existing = rows.values().filter(|n| n.parent == body && n.slot == slot);
            if let Some(n) = existing.next() {
                if !n.on || n.hash != part || existing.next().is_some() {
                    return Err(MISMATCH);
                }
                continue;
            }
            if rows.values().any(|n| n.hash == part) {
                return Err(MISMATCH);
            }
            return Ok(self.add(gun, body, slot, part, model, now));
        }
        Ok(Step::Done)
    }

    pub(super) fn tick(
        &mut self,
        base: u64,
        live: &Live<'_>,
        o: Owner,
        gun: Gun,
        now: u64,
    ) -> ResultW<bool> {
        let result = self.run(base, live, o, gun, now);
        if result != Ok(false) {
            self.closed = true;
        }
        result
    }

    fn run(&mut self, base: u64, live: &Live<'_>, o: Owner, gun: Gun, now: u64) -> ResultW<bool> {
        if !self.check(base, o, gun, now)? {
            return Ok(false);
        }
        let api = live.api;
        let unchanged = || {
            live.context() == Some((o.ped, o.inv))
                && live.carried(gun) == Some(false)
                && api.current(o.ped) != gun.hash
                && api.current_guid(o.ped) != Some(gun.id)
        };
        if !unchanged() {
            return Err(CHANGED);
        }
        let step = self.plan(gun, tree(api, o, gun)?, now)?;
        if step == Step::Wait {
            return Ok(false);
        }
        if !unchanged() {
            return Err(CHANGED);
        }
        // Recheck the exact parent immediately before each request. The
        // standard body must still be on this locker gun, never a sibling.
        let check = |id: Id, parent: Id, hash: u32, slot: u32, on: Option<bool>| -> ResultW<()> {
            let record = api.record(o.inv.into(), id).map_err(|_| UNREAD)?;
            let item = record.item().map_err(|_| UNREAD)?;
            if record.parent() != parent
                || item.hash != hash
                || item.slot != slot
                || on.is_some_and(|expected| expected != item.on)
            {
                return Err(CHANGED);
            }
            Ok(())
        };
        check(gun.id, o.locker, gun.hash, SAVED, None)?;
        if let Step::Add(owner, f) | Step::Equip(_, owner, f) = step
            && owner != gun.id
        {
            check(owner, gun.id, f.body, f.root, Some(true))?;
        }
        match step {
            Step::Add(owner, f) => {
                let reply = book_part(base, o.ped, o.inv, owner, f, false);
                log(format_args!(
                    "wheel stock model={:08X} slot={:08X} part={:08X} route={} code={}",
                    gun.hash, f.slot, f.part, reply.route, reply.code
                ));
                self.receipt(reply.code, now)?;
            }
            Step::Equip(id, owner, f) => {
                check(id, owner, f.part, f.slot, Some(false))?;
                api.equip(o.inv.into(), id, f.slot);
            }
            Step::Done => return Ok(true),
            Step::Wait => {}
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::super::variant_fit::Node;
    use super::*;
    use std::collections::BTreeSet;

    const G: Id = [10, 20];
    const BODY: Id = [11, 21];
    const FF: u32 = 0xF6F0_83A9;
    fn gun(hash: u32) -> Gun {
        Gun {
            id: G,
            hash,
            class: 2,
            name: "mock",
            worn: false,
        }
    }
    fn body(hash: u32) -> Node {
        let model = spec(hash).unwrap();
        Node {
            parent: G,
            hash: model.body,
            slot: model.root,
            on: true,
        }
    }

    #[test]
    fn stock_catalog_matches_named_variants_and_excludes_missing_data() {
        let mut size = (0, 0);
        let mut checked = 0;
        for &hash in models::HASHES {
            let Some(model) = spec(hash) else {
                assert!(matches!(hash, 0x9C7767FE | 0xCECD88AB | 0xF591E1D5));
                continue;
            };
            size.0 += 1;
            size.1 += model.parts.len();
            assert!(model.body != 0 && model.root != 0);
            let mut slots = BTreeSet::from([model.root]);
            let mut hashes = BTreeSet::from([model.body]);
            for &(slot, part) in model.parts {
                assert!(slot != 0 && part != 0 && slots.insert(slot) && hashes.insert(part));
            }
            for title in variants::names(hash) {
                let (part, slot) = variants::component(hash, title).unwrap();
                assert_eq!(slot, model.root);
                assert_ne!(part, model.body);
                assert!(variant_fit::supported(hash, title));
                checked += 1;
            }
        }
        assert_eq!(size, (53, 224));
        assert_eq!(checked, 121);
        assert!(!supported(0));
    }

    #[test]
    fn stock_round_trip_all_models_including_delayed_booking_and_equip() {
        for &hash in models::HASHES {
            let Some(model) = spec(hash) else {
                continue;
            };
            let mut stock = Stock::default();
            let g = gun(hash);
            let mut rows = Tree::new();
            let mut sent = Vec::new();
            let mut completed = false;
            for now in (0..9000).step_by(60) {
                match stock.plan(g, rows.clone(), now).unwrap() {
                    Step::Wait => {}
                    Step::Add(parent, fit) => {
                        let id = if sent.is_empty() {
                            BODY
                        } else {
                            [77, sent.len() as u64]
                        };
                        sent.push((parent, fit.slot, fit.part));
                        stock.receipt(0, now).unwrap();
                        assert_eq!(stock.plan(g, rows.clone(), now + 1), Ok(Step::Wait));
                        rows.insert(
                            id,
                            Node {
                                parent,
                                hash: fit.part,
                                slot: fit.slot,
                                on: false,
                            },
                        );
                    }
                    Step::Equip(id, parent, fit) => {
                        assert_eq!(stock.plan(g, rows.clone(), now + 1), Ok(Step::Wait));
                        let n = rows.get_mut(&id).unwrap();
                        assert_eq!(
                            (n.parent, n.hash, n.slot, n.on),
                            (parent, fit.part, fit.slot, false)
                        );
                        n.on = true;
                    }
                    Step::Done => {
                        completed = true;
                        break;
                    }
                }
            }
            let mut expected = vec![(G, model.root, model.body)];
            expected.extend(model.parts.iter().map(|&(slot, part)| (BODY, slot, part)));
            assert!(completed && rows.values().all(|n| n.on));
            assert_eq!(sent, expected);
        }
    }

    #[test]
    fn stock_preserves_inactive_children_and_does_not_replace_an_occupied_base() {
        let g = gun(FF);
        let node = body(FF);
        let mut stock = Stock::default();
        let rows = Tree::from([
            (BODY, node),
            (
                [50, 60],
                Node {
                    parent: BODY,
                    hash: 123,
                    slot: 456,
                    on: false,
                },
            ),
        ]);
        assert_eq!(stock.plan(g, rows.clone(), 0), Ok(Step::Wait));
        assert_eq!(stock.plan(g, rows, 180), Ok(Step::Done));
        for existing in [Node { on: false, ..node }, Node { hash: 123, ..node }] {
            let mut stock = Stock::default();
            let rows = Tree::from([(BODY, existing)]);
            assert_eq!(stock.plan(g, rows.clone(), 0), Ok(Step::Wait));
            assert!(stock.plan(g, rows, 180).is_err());
            assert!(stock.pending.is_none());
        }
    }

    #[test]
    fn stock_waits_for_engine_setup_and_preserves_extra_base_records() {
        let g = gun(FF);
        let mut stock = Stock::default();
        let mut rows = Tree::from([
            (
                BODY,
                Node {
                    on: false,
                    ..body(FF)
                },
            ),
            (
                [70, 21],
                Node {
                    hash: 101,
                    on: false,
                    ..body(FF)
                },
            ),
            (
                [70, 22],
                Node {
                    hash: 102,
                    on: false,
                    ..body(FF)
                },
            ),
        ]);
        assert_eq!(stock.plan(g, rows.clone(), 0), Ok(Step::Wait));
        rows.get_mut(&BODY).unwrap().on = true;
        assert_eq!(stock.plan(g, rows.clone(), 90), Ok(Step::Wait));
        rows.insert(
            [71, 22],
            Node {
                parent: BODY,
                hash: 123,
                slot: 456,
                on: true,
            },
        );
        assert_eq!(stock.plan(g, rows.clone(), 200), Ok(Step::Wait));
        assert_eq!(stock.plan(g, rows.clone(), 290), Ok(Step::Wait));
        assert_eq!(stock.plan(g, rows, 380), Ok(Step::Done));
        assert!(stock.pending.is_none());
    }

    #[test]
    fn stock_never_rebooks_a_lost_receipt_or_accepts_a_different_child() {
        let mut stock = Stock::default();
        let g = gun(FF);
        let mut rows = Tree::from([(BODY, body(FF))]);
        assert_eq!(stock.plan(g, rows.clone(), 0), Ok(Step::Wait));
        let Step::Add(parent, f) = stock.plan(g, rows.clone(), 180).unwrap() else {
            panic!()
        };
        stock.receipt(0, 180).unwrap();
        assert_eq!(stock.plan(g, rows.clone(), 500), Ok(Step::Wait));
        assert_eq!(stock.plan(g, rows.clone(), 2680), Err(PENDING));
        rows.insert(
            [12, 22],
            Node {
                parent,
                slot: f.slot,
                hash: f.part ^ 1,
                on: true,
            },
        );
        assert_eq!(stock.plan(g, rows.clone(), 600), Err(MISMATCH));
        rows.remove(&BODY);
        assert_eq!(stock.plan(g, rows, 700), Err(MISMATCH));
    }

    #[test]
    fn stock_binds_new_unworn_gun_and_bounds_busy_retries() {
        let o = Owner {
            ped: [1, 2],
            inv: 1,
            locker: [3, 4],
            actor: 11,
        };
        let g = gun(FF);
        let mut stock = Stock::default();
        assert_eq!(stock.check(0x140000000, o, g, 100), Ok(true));
        assert_eq!(
            stock.check(0x140000000, o, Gun { id: [12, 22], ..g }, 200),
            Err(CHANGED)
        );
        assert_eq!(
            stock.check(0x140000000, Owner { inv: 2, ..o }, g, 200),
            Err(CHANGED)
        );
        assert_eq!(stock.check(0x140000000, o, g, 10100), Err(PENDING));
        assert_eq!(
            Stock::default().check(0x140000000, o, Gun { worn: true, ..g }, 0),
            Err(CHANGED)
        );
        for now in [200, 350, 500] {
            stock.receipt(1, now).unwrap();
            assert_eq!(stock.next, now + 150);
        }
        assert_eq!(stock.receipt(1, 650), Err(REJECTED));
        assert_eq!(stock.receipt(5, 660), Err(REJECTED));
    }
}
