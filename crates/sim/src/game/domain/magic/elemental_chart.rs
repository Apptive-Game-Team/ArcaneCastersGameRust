//! Port of `J/game/domain/magic/ElementalChart.java`.

use super::element_type::ElementType;

// row: ATK, col: DEF
// Row and column are indexed by the ElementType declaration order. It used to read NATURE before
// WATER, which is not the enum order: the numbers were right and only the labels were wrong, so
// anyone editing a cell by counting along the header changed the wrong pair.
#[rustfmt::skip]
const CHART: [[f32; 7]; 7] = [
    // DEF       NONE  FIRE  WATER NATURE LIGHTNING ROCK  WIND
    /* NONE */      [1.0, 1.0,  1.0,  1.0,   1.0,      1.0,  1.0],
    /* FIRE */      [1.0, 1.0,  0.5,  2.0,   1.0,      1.0,  1.0],
    /* WATER */     [1.0, 2.0,  1.0,  0.5,   1.0,      1.0,  1.0],
    /* NATURE */    [1.0, 0.5,  2.0,  1.0,   2.0,      0.5,  1.0],
    /* LIGHTNING */ [1.0, 1.0,  1.0,  1.0,   1.0,      1.0,  1.0],
    /* ROCK */      [1.0, 0.5,  1.5,  1.5,   0.5,      1.5,  0.5],
    /* WIND */      [1.0, 1.0,  1.0,  1.0,   2.0,      2.0,  1.0],
];

pub fn get_multiplier(atk: ElementType, def: ElementType) -> f32 {
    CHART[atk as usize][def as usize]
}

/// The mean of every attack/defense pair. An empty side counts as `None`.
pub fn compute_pairwise_product_multiplier(
    atk_elements: &[ElementType],
    def_elements: &[ElementType],
) -> f32 {
    let atk_elements: &[ElementType] = if atk_elements.is_empty() {
        &[ElementType::None]
    } else {
        atk_elements
    };
    let def_elements: &[ElementType] = if def_elements.is_empty() {
        &[ElementType::None]
    } else {
        def_elements
    };

    let mut sum = 0.0f32;
    let mut count = 0;
    for &atk in atk_elements {
        for &def in def_elements {
            sum += get_multiplier(atk, def);
            count += 1;
        }
    }

    if count == 0 {
        return 1.0;
    }
    sum / count as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rows_as_attack_and_columns_as_defense() {
        assert_eq!(get_multiplier(ElementType::Fire, ElementType::Nature), 2.0);
        assert_eq!(get_multiplier(ElementType::Nature, ElementType::Fire), 0.5);
        assert_eq!(get_multiplier(ElementType::Rock, ElementType::Wind), 0.5);
    }

    #[test]
    fn averages_every_pair_and_treats_empty_as_none() {
        assert_eq!(compute_pairwise_product_multiplier(&[], &[]), 1.0);
        assert_eq!(
            compute_pairwise_product_multiplier(
                &[ElementType::Fire, ElementType::Water],
                &[ElementType::Nature]
            ),
            (2.0 + 0.5) / 2.0
        );
    }
}
