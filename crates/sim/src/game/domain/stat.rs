//! Port of `J/game/domain/Stat.java`.

use crate::game::util::source_key::SourceKey;

#[derive(Debug, Clone)]
pub struct Stat {
    original_stat: f32,
    modifier_percent: f32,
    // LinkedHashMap<Object, Float>: insertion order, a repeated source keeps its slot. The order
    // is the multiplication order, so it changes the float result.
    multipliers: Vec<(SourceKey, f32)>,
}

impl Stat {
    pub fn new(original_stat: f32) -> Self {
        Self::with_modifier(original_stat, 0.0)
    }

    pub fn with_modifier(original_stat: f32, modifier_percent: f32) -> Self {
        Self {
            original_stat,
            modifier_percent,
            multipliers: Vec::new(),
        }
    }

    pub fn get_modifier_percent(&self) -> f32 {
        self.modifier_percent
    }

    pub fn original_stat(&self) -> f32 {
        self.original_stat
    }

    pub fn set_modifier_percent(&mut self, modifier_percent: f32) {
        self.modifier_percent = modifier_percent;
    }

    pub fn add_percent(&mut self, delta_percent: f32) {
        self.modifier_percent += delta_percent;
    }

    pub fn get_floor_value(&self) -> i32 {
        self.total() as i32
    }

    pub fn set_multiplier(&mut self, source: SourceKey, multiplier: f32) {
        match self.multipliers.iter_mut().find(|(key, _)| *key == source) {
            Some(entry) => entry.1 = multiplier,
            None => self.multipliers.push((source, multiplier)),
        }
    }

    pub fn remove_multiplier(&mut self, source: SourceKey) {
        self.multipliers.retain(|(key, _)| *key != source);
    }

    pub fn total(&self) -> f32 {
        let mut total = self.original_stat * (1.0 + self.modifier_percent);
        for (_, multiplier) in &self.multipliers {
            total *= multiplier;
        }
        total
    }
}
