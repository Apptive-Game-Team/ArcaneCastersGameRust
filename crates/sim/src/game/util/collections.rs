//! `java.util.Collections.shuffle(List, Random)`, reimplemented bit for bit. No Java file maps
//! here one to one: Java takes it from the JDK.

use super::random::RandomGenerator;

/// `Collections.shuffle(list, rnd)`. Java walks a `RandomAccess` list (and any list shorter than
/// five) from the end, swapping each slot with one drawn by `rnd.nextInt(i)`; a list that is
/// neither is copied to an array and walked the same way, so the result is this for every list.
pub fn shuffle<T>(list: &mut [T], rnd: &mut dyn RandomGenerator) {
    for i in (2..=list.len()).rev() {
        let j = rnd.next_int_bound(i as i32) as usize;
        list.swap(i - 1, j);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::util::random::JavaRandom;

    // Expected orders printed by `Collections.shuffle(list, new Random(1L))` on OpenJDK 21.

    #[test]
    fn shuffles_ten_cards_like_java() {
        let mut cards: Vec<i64> = (1..=10).collect();
        shuffle(&mut cards, &mut JavaRandom::new(1));
        assert_eq!(cards, [7, 10, 8, 9, 5, 3, 1, 4, 2, 6]);
    }

    #[test]
    fn shuffles_a_thousand_cards_like_java() {
        let mut cards: Vec<i64> = (1..=1000).collect();
        shuffle(&mut cards, &mut JavaRandom::new(1));
        assert_eq!(cards[..8], [447, 991, 801, 544, 931, 737, 414, 66]);
    }

    #[test]
    fn leaves_short_lists_alone() {
        let mut empty: Vec<i64> = Vec::new();
        shuffle(&mut empty, &mut JavaRandom::new(1));
        assert!(empty.is_empty());

        let mut one = vec![5_i64];
        shuffle(&mut one, &mut JavaRandom::new(1));
        assert_eq!(one, [5]);
    }
}
