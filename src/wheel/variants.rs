//! Unique weapon names for the L1 wheel.
//!
//! Firearm IDs from ACDevkit/Kerosene, src/weapons_catalog.inc, kVariants
//! (MIT, see LICENSE-Kerosene). Names follow Cards/weapon-details.json so
//! “Black Eagle Import Kalinga” and “Iron & Oak WCR-1” resolve in the card index.

/// Match a direct child of this weapon in its designated slot. A standard
/// part or an unknown combination must leave the base weapon name intact.
pub(super) fn label(base: u32, part: u32, slot: u32) -> Option<&'static str> {
    VARIANTS
        .binary_search_by_key(&(base, part, slot), |row| (row.0, row.1, row.2))
        .ok()
        .map(|index| VARIANTS[index].3)
}

/// Never resolve a named part by its illustration, display suffix or model alone.
pub(super) fn component(base: u32, title: &str) -> Option<(u32, u32)> {
    let mut rows = VARIANTS
        .iter()
        .filter(|row| row.0 == base && row.3 == title);
    let &(_, part, slot, _) = rows.next()?;
    rows.next().is_none().then_some((part, slot))
}

/// All named cards for a model. This lists possibilities, never ownership.
pub(super) fn names(base: u32) -> impl Iterator<Item = &'static str> {
    let first = VARIANTS.partition_point(|row| row.0 < base);
    VARIANTS[first..]
        .iter()
        .take_while(move |row| row.0 == base)
        .map(|row| row.3)
}

/// Include the five Kerosene sniper models and the two additional families
/// whose unique cards are filed under Sniper Rifles in weapon-details.json.
pub(super) fn sniper(hash: u32) -> bool {
    matches!(
        hash,
        0xF6F0_83A9 // FF-50
        | 0x2F82_4957 // FF-SR
        | 0x13A8_DC79 // Laird 350
        | 0x3DB0_3763 // SM-69
        | 0xC4E9_D4ED // SMS-01
        | 0x5694_B416 // W-22
        | 0xE685_E32F // H&L Mediator (Mossy Mediator)
    )
}

// Sorted by (base, part, slot). Melee variants do not belong to firearm slots.
#[rustfmt::skip]
const VARIANTS: &[(u32, u32, u32, &str)] = &[
    // Kozlov Hind
    (0x01B4_2DD9, 0xDAE3_171D, 0x20CB_EDC5, "Little Cuba Hind"),
    // Laird 350
    (0x13A8_DC79, 0x0369_E5C7, 0x6A05_D6BC, "Fincredible Laird 350"),
    (0x13A8_DC79, 0x50B8_17D4, 0x6A05_D6BC, "Hunter's Laird 350"),
    (0x13A8_DC79, 0x639C_A278, 0x6A05_D6BC, "Kingfishers Laird 350"),
    (0x13A8_DC79, 0x9D58_7F85, 0x6A05_D6BC, "Mister Mangrove Laird 350"),
    (0x13A8_DC79, 0xB042_CA80, 0x6A05_D6BC, "Twin's Laird 350"),
    // Heathen
    (0x1CDD_313E, 0x1CDB_2CBB, 0xA4DB_D8CA, "Vice City Heathen"),
    (0x1CDD_313E, 0x4CD6_36AC, 0xA4DB_D8CA, "Kingpin Heathen"),
    // Verro
    (0x218C_BD7D, 0x92AC_39DC, 0x36F4_89AD, "Throttler Verro"),
    // W-10
    (0x241C_85A2, 0x3806_5D83, 0xFE5D_2084, "Chromium W-10"),
    (0x241C_85A2, 0x555E_2464, 0xFE5D_2084, "Little Friend W-10"),
    (0x241C_85A2, 0x7150_0633, 0xFE5D_2084, "Roxy's W-10"),
    (0x241C_85A2, 0x71CE_2F14, 0xFE5D_2084, "Tyrone's W-10"),
    (0x241C_85A2, 0x7334_A196, 0xFE5D_2084, "Moneymaker W-10"),
    (0x241C_85A2, 0x9B77_5A81, 0xFE5D_2084, "Bae-Luxe's W-10"),
    // Duke 556
    (0x298D_4E30, 0x00E2_92B5, 0x57D3_0765, "GRX 556"),
    (0x298D_4E30, 0x2D4B_3165, 0x57D3_0765, "Raul's CQB 556"),
    (0x298D_4E30, 0x2F1C_94E7, 0x57D3_0765, "Clunker 556"),
    (0x298D_4E30, 0x5F75_4AA1, 0x57D3_0765, "Star Spangled 556"),
    (0x298D_4E30, 0x60DA_F863, 0x57D3_0765, "Kolt & Associates 556"),
    (0x298D_4E30, 0x62DD_0D81, 0x57D3_0765, "Cold War 556"),
    (0x298D_4E30, 0x8AF6_ECB7, 0x57D3_0765, "Raul's Heist 556"),
    (0x298D_4E30, 0xD127_A8DF, 0x57D3_0765, "Cockroach Xtreme 556"),
    // Kalinga .50
    (0x29EB_8AE0, 0x51D3_A2E9, 0xE21F_83C8, "Convict Kalinga .50"),
    (0x29EB_8AE0, 0x6457_2C77, 0xE21F_83C8, "Gil's Kalinga .50"),
    (0x29EB_8AE0, 0x9D09_B5D0, 0xE21F_83C8, "Black Eagle Import Kalinga"),
    // AZ1200
    (0x2E40_179C, 0xFE76_50AC, 0x8272_885D, "Nitepower AZ1200"),
    // FF-SR
    (0x2F82_4957, 0xE965_13DC, 0xA09E_1E6F, "Internal Affairs FF-SR"),
    // Girardi ES9
    (0x362C_337E, 0x026F_10C5, 0x8FC3_C407, "Sand Storm ES9"),
    (0x362C_337E, 0x599A_84FE, 0x8FC3_C407, "Duval Signature ES9"),
    (0x362C_337E, 0xF823_D5F4, 0x8FC3_C407, "Quarter Mile ES9"),
    // Drifter
    (0x3A7F_4DE1, 0x11A1_B24A, 0xF21B_D861, "Dirty Drifter"),
    (0x3A7F_4DE1, 0x80CD_CB78, 0xF21B_D861, "Darknite Drifter"),
    // Deever Tech DSG
    (0x3B20_9582, 0x0BFA_B262, 0x7AC9_B65D, "Eris Fresh DSG"),
    (0x3B20_9582, 0x21C5_830F, 0x7AC9_B65D, "Pocketblast DSG"),
    // SM-69
    (0x3DB0_3763, 0x1D01_18BB, 0xE670_0882, "Firebreak SM-69"),
    (0x3DB0_3763, 0x7319_6453, 0xE670_0882, "FIB SM-69"),
    (0x3DB0_3763, 0xD1F5_9B29, 0xE670_0882, "Cruel Huntsman's SM-69"),
    (0x3DB0_3763, 0xF2AB_AE5D, 0xE670_0882, "Killtelligence SM-69"),
    // WCR1
    (0x40C2_BFB8, 0x3761_EB13, 0xA87E_A342, "Iron & Oak WCR-1"),
    // DW-9
    (0x42A2_194A, 0x5337_1ED1, 0xDA64_9DB4, "Dazzler DW-9"),
    (0x42A2_194A, 0x8792_91FC, 0xDA64_9DB4, "Furry DW-9"),
    // W-22
    (0x5694_B416, 0x0CB1_AC53, 0xCC27_6EE2, "Kingfishers W-22"),
    (0x5694_B416, 0xDBCA_DD80, 0xCC27_6EE2, "Redneck W-22"),
    // Klose K17
    (0x5875_B5DC, 0x4E1C_CD51, 0xBE0C_A251, "EJ's K17"),
    (0x5875_B5DC, 0x520E_3438, 0xBE0C_A251, "DWNPLY's K17"),
    (0x5875_B5DC, 0x64C5_A615, 0xBE0C_A251, "Nite Raptor K17"),
    (0x5875_B5DC, 0x818F_19BC, 0xBE0C_A251, "Caminos Signature K17"),
    (0x5875_B5DC, 0x97E2_2C2F, 0xBE0C_A251, "PTT Youngin$ K17"),
    (0x5875_B5DC, 0xC8DB_537A, 0xBE0C_A251, "San4San K17"),
    // Klose K17 MCD
    (0x58A6_DAA2, 0x0EB9_AEDE, 0x7E3A_4EBE, "Stoner K17 MCD"),
    (0x58A6_DAA2, 0x9E75_57A0, 0x7E3A_4EBE, "Dumpster K17 MCD"),
    // KZ-59
    (0x5DD5_E66D, 0x2C65_966E, 0x055B_AF0C, "Pete's KZ-59"),
    (0x5DD5_E66D, 0x619A_96E0, 0x055B_AF0C, "Nightmare KZ-59"),
    (0x5DD5_E66D, 0x6FF3_DB61, 0x055B_AF0C, "Marabunta Grande KZ-59"),
    (0x5DD5_E66D, 0xC487_DB86, 0x055B_AF0C, "La Polilla Negra KZ-59"),
    (0x5DD5_E66D, 0xE4E2_4E72, 0x055B_AF0C, "San4San KZ-59"),
    (0x5DD5_E66D, 0xEC0B_DC6A, 0x055B_AF0C, "Drug Mule KZ-59"),
    // BZI Vatra
    (0x5EA6_E528, 0x0A9F_3C6B, 0x7FD4_B26A, "Spangled Vatra"),
    (0x5EA6_E528, 0x2734_929A, 0x7FD4_B26A, "Kolt & Associates Vatra"),
    (0x5EA6_E528, 0x7AC0_1354, 0x7FD4_B26A, "Chronic Vatra"),
    (0x5EA6_E528, 0xC40F_3EC4, 0x7FD4_B26A, "Double Cross Vatra"),
    // KVGA-12
    (0x6231_5124, 0x79E5_735B, 0x55C2_9E75, "Final Chapter KVGA-12"),
    // Duke 1922
    (0x6370_1876, 0x0094_BE96, 0x5EA5_9A44, "The Silver 1922"),
    (0x6370_1876, 0x017F_9FED, 0x5EA5_9A44, "Martha's 1922"),
    (0x6370_1876, 0x5A29_7B68, 0x5EA5_9A44, "Brainwasher 1922"),
    (0x6370_1876, 0x70C4_D65D, 0x5EA5_9A44, "Raul's 1922"),
    (0x6370_1876, 0x9558_7C52, 0x5EA5_9A44, "Monty's 1922"),
    (0x6370_1876, 0x95CE_7B6C, 0x5EA5_9A44, "Money Bag 1922"),
    (0x6370_1876, 0xA815_1FF9, 0x5EA5_9A44, "Deadringer 1922"),
    (0x6370_1876, 0xDA24_8785, 0x5EA5_9A44, "Brian's 1922"),
    (0x6370_1876, 0xE60B_1C1F, 0x5EA5_9A44, "Russo's 1922"),
    // Mustang .357
    (0x6390_0E61, 0x1FFF_4D15, 0x31F8_9F84, "Honky Tonk Mustang .357"),
    (0x6390_0E61, 0x56D3_1B70, 0x31F8_9F84, "Couch Potato Mustang .357"),
    // MK Longshot
    (0x6EE1_85AC, 0xD93F_5080, 0x9F69_0BD6, "Woodhatch Longshot"),
    // Gorse 425
    (0x73C0_E6BD, 0x1EAC_0CE3, 0x0460_3BFB, "San4San Gorse 425"),
    (0x73C0_E6BD, 0x6DBB_EA37, 0x0460_3BFB, "Basher Gorse 425"),
    (0x73C0_E6BD, 0xF165_2289, 0x0460_3BFB, "Smuggler Gorse 425"),
    // W-14
    (0x7708_0F3E, 0x5E50_E4E2, 0x6AFF_FCD6, "Copperheads W-14"),
    (0x7708_0F3E, 0x6980_D289, 0x6AFF_FCD6, "Shack Attack W-14"),
    // Type 9
    (0x817F_229B, 0x4C72_7943, 0x9AAB_A63A, "Neon Sunset Type 9"),
    (0x817F_229B, 0xF7D3_F9B2, 0x9AAB_A63A, "Conspiracist Type 9"),
    (0x817F_229B, 0xFFB3_151D, 0x9AAB_A63A, "Marabunta Grande Type 9"),
    // Comshot 12
    (0x8A47_693C, 0xA634_A68B, 0x6D6A_06CF, "Unpacked Comshot 12"),
    (0x8A47_693C, 0xEC55_2A26, 0x6D6A_06CF, "Hellspawn Comshot 12"),
    // VF5
    (0x9B87_7501, 0x6856_D78E, 0xA67D_2C84, "Guardia Brothers VF5"),
    (0x9B87_7501, 0x9DA1_86B7, 0xA67D_2C84, "Crabshack VF5"),
    (0x9B87_7501, 0xE0FB_4976, 0xA67D_2C84, "Midlife Crisis VF5"),
    // Schlamm DRX
    (0x9FCA_D864, 0x20F8_5842, 0x8F9E_D57C, "Rogue Alpha DRX"),
    (0x9FCA_D864, 0xFA45_F3CF, 0x8F9E_D57C, "The Patriarch DRX"),
    // Nipper .38
    (0xA0F6_D6A7, 0x3A6B_BCFC, 0xF9C2_DF2E, "Mahi Nipper .38"),
    (0xA0F6_D6A7, 0x4B76_ED28, 0xF9C2_DF2E, "Zodiac Nipper .38"),
    (0xA0F6_D6A7, 0xB1AC_303B, 0xF9C2_DF2E, "Assassin Nipper .38"),
    (0xA0F6_D6A7, 0xE467_D276, 0xF9C2_DF2E, "Turnt Nipper .38"),
    (0xA0F6_D6A7, 0xF71D_D6DE, 0xF9C2_DF2E, "Low Point Nipper .38"),
    // Super400
    (0xA4C5_1AAE, 0x0D6F_81AE, 0x2026_EBBB, "Hostile Super400"),
    (0xA4C5_1AAE, 0x4024_A027, 0x2026_EBBB, "Bruiser Super400"),
    // Akulus
    (0xA96D_4140, 0x4B9F_C780, 0x2522_B031, "Swamp Bait Akulus"),
    (0xA96D_4140, 0xCFE4_614A, 0x2522_B031, "Kingfishers Akulus"),
    // H&L .38
    (0xB094_2FB7, 0x2470_8D4A, 0x2760_8C92, "Cargo H&L .38"),
    (0xB094_2FB7, 0xB45B_016E, 0x2760_8C92, "Lyle's H&L .38"),
    (0xB094_2FB7, 0xD658_7A06, 0x2760_8C92, "Donnie's H&L .38"),
    (0xB094_2FB7, 0xDD6A_1FB3, 0x2760_8C92, "Ride Free H&L .38"),
    (0xB094_2FB7, 0xE7A2_7CDF, 0x2760_8C92, "Jack Sheepe H&L .38"),
    // VF-G1
    (0xB371_B958, 0x9F65_ABB0, 0x28C5_5020, "La Polilla Negra VF-G1"),
    // Girardi ES18
    (0xB46F_4EFE, 0xAB65_7CD9, 0x8DD7_9903, "The Guardian ES18"),
    // SMS-01
    (0xC4E9_D4ED, 0x9BA4_3839, 0xE865_FAB8, "Gun Nut SMS-01"),
    (0xC4E9_D4ED, 0xF80B_FC1E, 0xE865_FAB8, "IAA SMS-01"),
    // M306 TMR
    (0xCF33_9C0D, 0xD685_6F41, 0x15CA_B0CF, "Black Eagle Import M306 TMR"),
    // FRA
    (0xD20C_3144, 0xE2D3_31AF, 0xCE7B_3DBB, "Guardia Brothers FRA"),
    // MK Shortstraw
    (0xDD26_FA33, 0xE6E3_A4E2, 0xAB6E_01BD, "Final Chapter Shortstraw"),
    // H&L Mediator
    (0xE685_E32F, 0x0616_263A, 0x96FA_C192, "Mossy Mediator"),
    // VF5C
    (0xEDDA_1BF8, 0xE2E0_0556, 0xB548_F796, "Scrapper VF5C"),
    // Moreland 850
    (0xF238_661C, 0xA0BB_0FA6, 0x8840_974A, "Gutterball Moreland 850"),
    (0xF238_661C, 0xA9D4_522F, 0x8840_974A, "CPD Moreland 850"),
    (0xF238_661C, 0xFC3C_459D, 0x8840_974A, "Watcher Pro Moreland 850"),
    // LMG 6
    (0xF2FB_85F4, 0x0DCC_553C, 0x44FD_AD6B, "Mercenary LMG 6"),
    (0xF2FB_85F4, 0x9C1B_F672, 0x44FD_AD6B, "Francisco's LMG 6"),
    // Hobo
    (0xF6A4_9C8C, 0x8BE3_AA44, 0xB051_6924, "Backdoor Hobo"),
    (0xF6A4_9C8C, 0xD797_9F08, 0xB051_6924, "Marabunta Grande Hobo"),
    // FF-50
    (0xF6F0_83A9, 0x8115_09A3, 0x3339_B2CD, "Island Poacher FF-50"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_variant_has_one_exact_lookup_and_card_name() {
        let mut models = HashSet::new();
        let mut parts = HashSet::new();
        let mut cards = HashSet::new();
        assert_eq!(VARIANTS.len(), 121);
        let mut previous = None;
        for &(base, part, slot, name) in VARIANTS {
            assert!(previous < Some((base, part, slot)));
            previous = Some((base, part, slot));
            assert!(base != 0 && part != 0 && slot != 0);
            models.insert(base);
            assert!(parts.insert(part));
            assert!(!name.is_empty() && cards.insert(name));
            assert_eq!(label(base, part, slot), Some(name));
            assert_eq!(component(base, name), Some((part, slot)));
            assert_eq!(component(0, name), None);
            assert_eq!(component(base, ""), None);
            assert_eq!(label(0, part, slot), None);
            assert_eq!(label(base, 0, slot), None);
            assert_eq!(label(base, part, 0), None);
        }
        assert_eq!(models.len(), 46);
        assert_eq!(
            models
                .iter()
                .flat_map(|&base| names(base))
                .collect::<HashSet<_>>(),
            cards
        );
        assert_eq!(names(0).next(), None);
        assert_eq!(names(u32::MAX).next(), None);
        assert_eq!(
            names(0x5694_B416).collect::<Vec<_>>(),
            ["Kingfishers W-22", "Redneck W-22"]
        );
        assert_eq!(names(0xE685_E32F).collect::<Vec<_>>(), ["Mossy Mediator"]);
    }

    #[test]
    fn only_a_matching_firearm_part_and_slot_can_replace_the_base_name() {
        let ff50 = 0xF6F0_83A9;
        let ffsr = 0x2F82_4957;
        let poacher = 0x8115_09A3;
        let ff50_slot = 0x3339_B2CD;
        let ffsr_slot = 0xA09E_1E6F;
        assert_eq!(
            label(ff50, poacher, ff50_slot),
            Some("Island Poacher FF-50")
        );
        assert_eq!(
            label(ffsr, 0xE965_13DC, ffsr_slot),
            Some("Internal Affairs FF-SR")
        );
        assert_eq!(label(ffsr, poacher, ff50_slot), None);
        assert_eq!(label(ff50, poacher, ffsr_slot), None);
        assert_eq!(label(ff50, 0x8B6E_8985, ff50_slot), None);
        assert_eq!(label(0x8D61_85FC, 0xB8C9_2E0F, 0x4E4E_82C8), None); // Cursed Knife
    }

    #[test]
    fn sniper_families_cover_every_named_sniper_card() {
        // Independent list of unique Sniper Rifles in Cards/weapon-details.json.
        let expected = [
            "Cruel Huntsman's SM-69",
            "FIB SM-69",
            "Fincredible Laird 350",
            "Firebreak SM-69",
            "Gun Nut SMS-01",
            "Hunter's Laird 350",
            "IAA SMS-01",
            "Internal Affairs FF-SR",
            "Island Poacher FF-50",
            "Killtelligence SM-69",
            "Kingfishers Laird 350",
            "Kingfishers W-22",
            "Mister Mangrove Laird 350",
            "Mossy Mediator",
            "Redneck W-22",
            "Twin's Laird 350",
        ];
        let mut actual = Vec::new();
        let mut models = HashSet::new();
        for &(base, part, slot, _) in VARIANTS {
            if sniper(base) {
                models.insert(base);
                actual.push(label(base, part, slot).unwrap());
            }
        }
        actual.sort_unstable();
        assert_eq!(actual, expected);
        assert_eq!(models.len(), 7);
        let mut listed: Vec<_> = models.into_iter().flat_map(names).collect();
        listed.sort_unstable();
        assert_eq!(listed, expected);
        assert!(!sniper(0));
        assert!(!sniper(0x29EB_8AE0)); // Kalinga .50
        assert!(!sniper(0x8115_09A3)); // variant part, not a base
    }
}
