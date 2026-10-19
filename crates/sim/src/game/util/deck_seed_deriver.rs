//! Port of `J/game/util/DeckSeedDeriver.java`.

const LEFT_DECK_SALT: i64 = 0x4c45_4654;
const RIGHT_DECK_SALT: i64 = 0x52_4947_4854;

pub fn for_left_deck(session_seed: i64) -> i64 {
    derive(session_seed, LEFT_DECK_SALT)
}

pub fn for_right_deck(session_seed: i64) -> i64 {
    derive(session_seed, RIGHT_DECK_SALT)
}

fn derive(session_seed: i64, side_salt: i64) -> i64 {
    let mut seed = (session_seed ^ side_salt) as u64;
    seed ^= seed >> 33;
    seed = seed.wrapping_mul(0xff51_afd7_ed55_8ccd);
    seed ^= seed >> 33;
    seed = seed.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    seed ^= seed >> 33;
    seed as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    // Values printed by the Java derivation on OpenJDK 21.
    #[test]
    fn derives_the_java_seeds() {
        assert_eq!(for_left_deck(0x0123_4567_89ab_cdef), -6626536486652210521);
        assert_eq!(for_right_deck(0x0123_4567_89ab_cdef), 227691149224014156);
    }
}
