use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PedModelName {
    pub model_name: &'static str,
    pub display_name: Option<&'static str>,
}

static VERIFIED_PED_NAMES: LazyLock<HashMap<u64, PedModelName>> = LazyLock::new(|| {
    let mut names = HashMap::new();
    for (line_number, line) in include_str!("ped_model_names.tsv").lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split('\t');
        let hash = fields
            .next()
            .expect("ped model name record must have a hash");
        let model_name = fields
            .next()
            .expect("ped model name record must have a model name");
        let display_name = fields.next().filter(|name| !name.is_empty());
        assert!(
            fields.next().is_none(),
            "ped model name record {} has extra fields",
            line_number + 1
        );
        let hash64 =
            u64::from_str_radix(hash, 16).expect("ped model name record must start with hex");
        assert!(
            !model_name.is_empty(),
            "ped model name record {} has no name",
            line_number + 1
        );
        assert!(
            names
                .insert(
                    hash64,
                    PedModelName {
                        model_name,
                        display_name,
                    }
                )
                .is_none(),
            "duplicate hash64 in ped model name catalog: {hash}"
        );
    }
    names
});

pub fn lookup(hash64: u64) -> Option<PedModelName> {
    VERIFIED_PED_NAMES.get(&hash64).copied()
}

#[cfg(test)]
mod tests {
    use super::lookup;

    #[test]
    fn resolves_known_model_ids_and_keeps_unknowns_unlabeled() {
        let player = lookup(0x6b13_b6b4_3f95_9856).unwrap();
        assert_eq!(player.model_name, "player_story000_00");
        assert_eq!(player.display_name, None);

        let alex = lookup(0x82c9_b129_7f82_b78f).unwrap();
        assert_eq!(alex.model_name, "cs_alex");
        assert_eq!(alex.display_name, Some("Alex"));
        assert_eq!(lookup(0), None);
    }
}
