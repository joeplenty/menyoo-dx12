//! Story-mode locker firearms, game 1.0.2.1. IDs and short model names follow
//! ACDevkit/Kerosene's weapons_catalog.inc, groups 0–9 (see LICENSE-Kerosene).
//! Eligibility still requires an owned record in the active character's locker.

// Keep the hashes used for the live type lookup and the display names together.
macro_rules! models {
    ($($hash:literal => $name:literal),+ $(,)?) => {
        pub(super) const HASHES: &[u32] = &[$($hash),+];

        pub(super) fn name(hash: u32) -> Option<&'static str> {
            match hash {
                $($hash => Some($name),)+
                _ => None,
            }
        }
    };
}

models! {
    0x6370_1876 => "Duke 1922",
    0x29EB_8AE0 => "Kalinga .50",
    0x362C_337E => "Girardi ES9",
    0xB46F_4EFE => "Girardi ES18",
    0x5875_B5DC => "Klose K17",
    0x58A6_DAA2 => "Klose K17 MCD",
    0x9FCA_D864 => "Schlamm DRX",
    0xA0F6_D6A7 => "Nipper .38",
    0x6390_0E61 => "Mustang .357",
    0xB094_2FB7 => "H&L .38",
    0x796A_1F2A => "H&L Morgan",
    0xA96D_4140 => "Akulus",
    0x40C2_BFB8 => "WCR1",
    0x78F7_8BAD => "PD-90",
    0x5EA6_E528 => "BZI Vatra",
    0x3B20_9582 => "Deever Tech DSG",
    0x42A2_194A => "DW-9",
    0x9B87_7501 => "VF5",
    0xEDDA_1BF8 => "VF5C",
    0x241C_85A2 => "W-10",
    0x817F_229B => "Type 9",
    0xD20C_3144 => "FRA",
    0x298D_4E30 => "Duke 556",
    0x1CDD_313E => "Heathen",
    0x01B4_2DD9 => "Kozlov Hind",
    0x5DD5_E66D => "KZ-59",
    0xB371_B958 => "VF-G1",
    0xE685_E32F => "H&L Mediator",
    0xACBF_3E81 => "M306",
    0xCF33_9C0D => "M306 TMR",
    0x7708_0F3E => "W-14",
    0x5694_B416 => "W-22",
    0x73C0_E6BD => "Gorse 425",
    0xF238_661C => "Moreland 850",
    0x2E40_179C => "AZ1200",
    0xA4C5_1AAE => "Super400",
    0x218C_BD7D => "Verro",
    0x8A47_693C => "Comshot 12",
    0x6231_5124 => "KVGA-12",
    0x6EE1_85AC => "MK Longshot",
    0xDD26_FA33 => "MK Shortstraw",
    0x3A7F_4DE1 => "Drifter",
    0xF6A4_9C8C => "Hobo",
    0xF6F0_83A9 => "FF-50",
    0x2F82_4957 => "FF-SR",
    0x13A8_DC79 => "Laird 350",
    0x3DB0_3763 => "SM-69",
    0xC4E9_D4ED => "SMS-01",
    0xD188_2243 => "M350",
    0xF2FB_85F4 => "LMG 6",
    0x7115_D13A => "GLR40",
    0x1FEF_3CBD => "H-AT",
    0x9A60_5B86 => "Boomer",
    0x9C77_67FE => "Bullhead",
    0xCECD_88AB => "Flasher",
    0xF591_E1D5 => "Shocker",
}

// Fallback display only. Never substitute a guessed class in a transfer.
pub(super) fn long_family(hash: u32) -> bool {
    HASHES[13..].contains(&hash) && !matches!(hash, 0xCECD_88AB | 0xF591_E1D5)
}

/// Use the game's carry type, as in Kerosene's carry::weaponClass. Read it
/// using the original type recorded before temporary vehicle overrides.
pub(super) fn weapon(hash: u32, weapon_type: u32) -> Option<(u8, &'static str)> {
    let class = match weapon_type {
        2 => 1, // Short arm
        3 => 2, // Long arm
        _ => return None,
    };
    Some((class, name(hash)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn wheel_models_use_the_live_carry_type_only() {
        assert_eq!(HASHES.len(), 56);
        let mut labels = BTreeSet::new();
        for &id in HASHES {
            let label = name(id).unwrap();
            assert!(!label.is_empty() && labels.insert(label));
            assert_eq!(weapon(id, 2), Some((1, label)));
            assert_eq!(weapon(id, 3), Some((2, label)));
            for ty in [0, 1, 4, 5, u32::MAX] {
                assert_eq!(weapon(id, ty), None);
            }
        }
        assert_eq!(weapon(0x5875_B5DC, 2), Some((1, "Klose K17")));
        assert_eq!(weapon(0x6231_5124, 3), Some((2, "KVGA-12")));
        assert_eq!(weapon(0xF6F0_83A9, 3), Some((2, "FF-50")));
        assert_eq!(weapon(0x2F82_4957, 3), Some((2, "FF-SR")));
    }

    #[test]
    fn wheel_models_exclude_story_copies_tools_and_unknowns() {
        for id in [
            0xA13B_CF8E,
            0x5DDF_8E20,
            0x7F02_43FE,
            0xE33B_F980, // Story versions
            0x5595_784F,
            0xC24E_18BF,
            0x8D61_85FC, // Unarmed, grenade, knife
            0,
            u32::MAX,
        ] {
            assert_eq!(name(id), None);
            assert_eq!(weapon(id, 2), None);
            assert_eq!(weapon(id, 3), None);
        }
    }
}
