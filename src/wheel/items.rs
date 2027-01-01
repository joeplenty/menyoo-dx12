//! L1 non-firearm selection. IDs follow Kerosene weapons_catalog.inc groups
//! 10–12 plus the playable clubs, racket and gas can (see LICENSE-Kerosene).
//! These tags describe wheel sectors. They do not establish ownership,
//! persistence, or permission to remove an existing inventory record.

pub(crate) const MELEE: u8 = 3;
pub(crate) const THROW: u8 = 4;
pub(crate) const BLUNT: u8 = 5;

// Keep the portrait aliases distinct. Only the iron matches the stock Golf Club card.
pub(crate) const ITEMS: &[(u32, u8, &str)] = &[
    // 7:30 — knives and close-combat gear
    (0x4969_611C, MELEE, "Combat Knife"),
    (0x6B99_2EEE, MELEE, "Hunting Knife"),
    (0xA17B_7528, MELEE, "Survival Knife"),
    (0x8D61_85FC, MELEE, "Bushcraft Knife"),
    (0xEC26_DA4A, MELEE, "Diving Knife"),
    (0xBB98_E9A9, MELEE, "EDC Knife"),
    (0x3DEF_9F33, MELEE, "Switchblade"),
    (0xED6E_6008, MELEE, "Machete"),
    (0x3043_58ED, MELEE, "Baton"),
    (0xE957_8D10, MELEE, "Brass Knuckles"),
    (0x98E7_9C22, MELEE, "Chef's Knife"),
    (0xD5B2_8DE0, MELEE, "Cleaver"),
    (0x1F1A_340C, MELEE, "Fillet Knife"),
    (0x8A54_5EC9, MELEE, "Vegetable Knife"),
    // 10:30 — throwables and the fuel can
    (0xC24E_18BF, THROW, "Frag Grenade"),
    (0x82AC_E2D4, THROW, "Flash Grenade"),
    (0x517A_B3F0, THROW, "Molotov"),
    (0x25EA_E03C, THROW, "Sticky Bomb"),
    (0xA2FB_1CAE, THROW, "Gas Can"),
    // 3:00 — carried clubs and tools
    (0x29E4_8687, BLUNT, "Baseball Bat"),
    (0xA856_495A, BLUNT, "Aluminum Bat"),
    (0x2ADA_4BA0, BLUNT, "Pipe Wrench"),
    (0xDC97_2F17, BLUNT, "Pipe Wrench #2"),
    (0x5357_41A4, BLUNT, "Wrench"),
    (0x6531_E559, BLUNT, "Wrench #2"),
    (0xC64C_C482, BLUNT, "Torque Wrench"),
    (0xD39B_ACD9, BLUNT, "Crowbar"),
    (0x2EDA_FB4B, BLUNT, "Pipe"),
    (0x3BB4_EDF6, BLUNT, "Claw Hammer"),
    (0x573F_E73A, BLUNT, "Claw Hammer #2"),
    (0xF59F_9D17, BLUNT, "Claw Hammer #3"),
    (0x92B2_4A47, BLUNT, "Club Hammer"),
    (0x72E7_B75C, BLUNT, "Mallet"),
    (0x027D_F103, BLUNT, "Sledgehammer"),
    (0xFB1F_3128, BLUNT, "Shovel"),
    (0x57DF_654F, BLUNT, "Shovel #2"),
    (0xCD41_EFD4, BLUNT, "Shovel #3"),
    (0x44B3_E022, BLUNT, "Spade"),
    (0x25DC_BACC, BLUNT, "Pool Cue"),
    (0x0208_AC5F, BLUNT, "Golf Club (Driver)"),
    (0x2B14_D923, BLUNT, "Golf Club"),
    (0x6D3C_24F6, BLUNT, "Golf Club (Wedge)"),
    (0x1D1E_ABBB, BLUNT, "Golf Club (Putter)"),
    (0x74FB_F8D2, BLUNT, "Golf Club (Mini Putter)"),
    (0x7B80_6ACE, BLUNT, "Tennis Racket"),
];

pub(crate) fn info(hash: u32) -> Option<(u8, &'static str)> {
    ITEMS
        .iter()
        .find(|r| r.0 == hash)
        .map(|&(_, class, name)| (class, name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn wheel_item_types_cover_catalog_and_keep_aliases_distinct() {
        let mut ids = HashSet::new();
        let mut labels = HashSet::new();
        let mut counts = [0usize; 3];
        for &(id, kind, name) in ITEMS {
            assert!(ids.insert(id) && labels.insert(name));
            assert!(matches!(kind, MELEE | THROW | BLUNT));
            assert!(!name.trim().is_empty());
            assert_eq!(info(id), Some((kind, name)));
            counts[(kind - MELEE) as usize] += 1;
        }
        assert_eq!(counts, [14, 5, 26]);
        assert_eq!(info(0x3043_58ED), Some((MELEE, "Baton")));
        assert_eq!(info(0x4969_611C), Some((MELEE, "Combat Knife")));
        assert_eq!(info(0xC24E_18BF), Some((THROW, "Frag Grenade")));
        assert_eq!(info(0xA2FB_1CAE), Some((THROW, "Gas Can")));
        assert_eq!(info(0x29E4_8687), Some((BLUNT, "Baseball Bat")));
        assert_eq!(info(0x2ADA_4BA0), Some((BLUNT, "Pipe Wrench")));
    }

    #[test]
    fn wheel_item_types_exclude_story_guns_unarmed_tools_and_toys() {
        for id in [
            0x9B1C_613C,
            0xA120_AF7B, // Binoculars
            0xA602_3444,
            0xCCCA_787D,
            0xD17E_2826, // Camera, rod and metal detector
            0x665A_20B5,
            0xB77A_8708,
            0x4828_1305, // Toy and minigame items
            0x7834_603F,
            0x5595_784F, // Unknown throwable and unarmed
            0xA13B_CF8E,
            0x5DDF_8E20,
            0x7F02_43FE,
            0xE33B_F980, // Story-only
            0xF6F0_83A9,
            0xF591_E1D5, // Firearms are in their own catalog
            0,
            u32::MAX,
        ] {
            assert_eq!(info(id), None);
        }
    }
}
