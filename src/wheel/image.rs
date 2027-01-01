//! Full weapon names match the locker card aliases, including the manufacturer.
//! Labels describe the picture only. Carry slots always use the live
//! weapon class. No card files are embedded or written by this module.

use crate::previews::{PreviewKind, PreviewSpec, slugify};
use crate::wheel_items as items;

// Same item hashes as models.rs. Keep the full indexed names here
// so the HUD can resolve a card even when a custom names.json changes its title.
const CARDS: &[(u32, &str, &str, &str)] = &[
    (0x6370_1876, "Duke 1922", "Pistol", "pistols"),
    (0x29EB_8AE0, "Fairview Kalinga .50", "Pistol", "pistols"),
    (0x362C_337E, "Girardi ES9", "Pistol", "pistols"),
    (0xB46F_4EFE, "Girardi ES18", "Pistol", "pistols"),
    (0x5875_B5DC, "Klose K17", "Pistol", "pistols"),
    (0x58A6_DAA2, "Klose K17 MCD", "Pistol", "pistols"),
    (0x9FCA_D864, "Schlamm DRX", "Pistol", "pistols"),
    (0xA0F6_D6A7, "Scorpio Nipper .38", "Pistol", "pistols"),
    (0x6390_0E61, "Duke Mustang .357", "Revolver", "pistols"),
    (0xB094_2FB7, "Hawk & Little .38", "Revolver", "pistols"),
    (0x796A_1F2A, "Hawk & Little Morgan", "Revolver", "pistols"),
    (0xA96D_4140, "Scorpio Akulus", "Revolver", "pistols"),
    (0x40C2_BFB8, "Wortham WCR1", "Revolver", "pistols"),
    (0x78F7_8BAD, "AdB PD-90", "SMG", "smgs"),
    (0x5EA6_E528, "BZI Vatra", "SMG", "smgs"),
    (0x3B20_9582, "Deever Tech DSG", "SMG", "smgs"),
    (0x42A2_194A, "Schlamm DW-9", "SMG", "smgs"),
    (0x9B87_7501, "Vom Feuer VF5", "SMG", "smgs"),
    (0xEDDA_1BF8, "Vom Feuer VF5C", "SMG", "smgs"),
    (0x241C_85A2, "Wortham W-10", "SMG", "smgs"),
    (0x817F_229B, "Zhang Wu Type 9", "SMG", "smgs"),
    (0xD20C_3144, "AdB FRA", "Assault rifle", "rifles"),
    (0x298D_4E30, "Duke 556", "Assault rifle", "rifles"),
    (0x1CDD_313E, "Hillinger Heathen", "Assault rifle", "rifles"),
    (0x01B4_2DD9, "Kozlov Hind", "Assault rifle", "rifles"),
    (0x5DD5_E66D, "Kozlov KZ-59", "Assault rifle", "rifles"),
    (0xB371_B958, "Vom Feuer VF-G1", "Assault rifle", "rifles"),
    (0xE685_E32F, "Hawk & Little Mediator", "Rifle", "rifles"),
    (0xACBF_3E81, "Hillinger M306", "Rifle", "rifles"),
    (0xCF33_9C0D, "Hillinger M306 TMR", "Rifle", "rifles"),
    (0x7708_0F3E, "Wortham W-14", "Rifle", "rifles"),
    (0x5694_B416, "Wortham W-22", "Rifle", "rifles"),
    (
        0x73C0_E6BD,
        "Fortune & Son Gorse 425",
        "Shotgun",
        "shotguns",
    ),
    (
        0xF238_661C,
        "Fortune & Son Moreland 850",
        "Shotgun",
        "shotguns",
    ),
    (0x2E40_179C, "Girardi AZ1200", "Shotgun", "shotguns"),
    (0xA4C5_1AAE, "Girardi Super400", "Shotgun", "shotguns"),
    (0x218C_BD7D, "Girardi Verro", "Shotgun", "shotguns"),
    (0x8A47_693C, "Goodwin Comshot 12", "Shotgun", "shotguns"),
    (0x6231_5124, "Kozlov KVGA-12", "Shotgun", "shotguns"),
    (0x6EE1_85AC, "Mason & Keen Longshot", "Shotgun", "shotguns"),
    (
        0xDD26_FA33,
        "Mason & Keen Shortstraw",
        "Shotgun",
        "shotguns",
    ),
    (0x3A7F_4DE1, "Shrewsbury Drifter", "Shotgun", "shotguns"),
    (0xF6A4_9C8C, "Shrewsbury Hobo", "Shotgun", "shotguns"),
    (0xF6F0_83A9, "Fairview FF-50", "Sniper rifle", "snipers"),
    (0x2F82_4957, "Fairview FF-SR", "Sniper rifle", "snipers"),
    (
        0x13A8_DC79,
        "Fortune & Son Laird 350",
        "Sniper rifle",
        "snipers",
    ),
    (0x3DB0_3763, "Shrewsbury SM-69", "Sniper rifle", "snipers"),
    (0xC4E9_D4ED, "Shrewsbury SMS-01", "Sniper rifle", "snipers"),
    (0xD188_2243, "AdB M350", "Machine gun", "heavy"),
    (0xF2FB_85F4, "Goodwin LMG 6", "Machine gun", "heavy"),
    (0x7115_D13A, "Deever Tech GLR40", "Launcher", "heavy"),
    (0x1FEF_3CBD, "Hauners H-AT", "Launcher", "heavy"),
    (0x9A60_5B86, "Hillinger Boomer", "Launcher", "heavy"),
    (0x9C77_67FE, "Arras Bullhead", "Harpoon gun", "special"),
    (0xCECD_88AB, "Arras Flasher", "Flare gun", "special"),
    (0xF591_E1D5, "Coil Shocker", "Stun gun", "special"),
];

pub(crate) fn spec(hash: u32) -> Option<PreviewSpec> {
    let (title, label, category) = if let Some((kind, name)) = items::info(hash) {
        let category = if kind == items::THROW {
            "throwables"
        } else {
            "melee"
        };
        (name, name, category)
    } else {
        let &(_, title, label, category) = CARDS.iter().find(|row| row.0 == hash)?;
        (title, label, category)
    };
    Some(PreviewSpec {
        kind: PreviewKind::Weapon,
        title: title.into(),
        subtitle: label.into(),
        badge: label.into(),
        exact_slug: slugify(title),
        hash_hex: format!("{hash:08x}"),
        category_slug: category.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::previews::canonical_card_key;
    use std::collections::HashSet;

    #[test]
    fn wheel_card_ids_and_aliases_are_unique() {
        let mut ids = HashSet::new();
        let mut aliases = HashSet::new();
        for &(hash, title, _, _) in CARDS {
            let entry = spec(hash).unwrap();
            assert_eq!(entry.kind, PreviewKind::Weapon);
            assert_eq!(entry.title, title);
            assert_eq!(entry.hash_hex, format!("{hash:08x}"));
            assert!(ids.insert(hash));
            assert!(aliases.insert(canonical_card_key(&entry.exact_slug)));
        }
        assert_eq!(ids.len(), 56);
        assert_eq!(spec(0x01B4_2DD9).unwrap().hash_hex, "01b42dd9");
        assert_eq!(spec(0x6231_5124).unwrap().title, "Kozlov KVGA-12");
        assert_eq!(spec(0xF6F0_83A9).unwrap().title, "Fairview FF-50");
        assert_eq!(spec(0x2F82_4957).unwrap().title, "Fairview FF-SR");
        assert_eq!(spec(0xCECD_88AB).unwrap().exact_slug, "arras_flasher");
        assert!(spec(0).is_none() && spec(u32::MAX).is_none());
    }

    #[test]
    fn wheel_item_images_have_exact_aliases_and_no_firearm_collisions() {
        let mut keys = HashSet::new();
        for &(id, kind, label) in items::ITEMS {
            let entry = spec(id).unwrap();
            assert!(!CARDS.iter().any(|v| v.0 == id));
            assert_eq!(entry.subtitle, label);
            assert_eq!(entry.category_slug == "throwables", kind == items::THROW);
            assert_eq!(entry.hash_hex, format!("{id:08x}"));
            assert!(keys.insert(canonical_card_key(&entry.title)));
        }
        assert_eq!(spec(0xC24E_18BF).unwrap().title, "Frag Grenade");
        assert_eq!(spec(0x29E4_8687).unwrap().exact_slug, "baseball_bat");
        assert_eq!(spec(0x2B14_D923).unwrap().title, "Golf Club");
        assert_ne!(
            spec(0x2ADA_4BA0).unwrap().title,
            spec(0xDC97_2F17).unwrap().title
        );
        assert!(spec(0x9B1C_613C).is_none());
    }
}
