//! Port of `J/game/domain/pve/PveWinCondition.java`.
//!
//! `dto::pve::pve_objective_dto` still carries a placeholder enum of the same name (that file
//! belongs to the loop track, which points its TODO here). `PveObjectiveSystem` converts this
//! domain enum into the DTO one with `From`; once the DTO file imports this type the conversion
//! becomes the identity and can be deleted.

use crate::game::dto::pve::pve_objective_dto::PveWinCondition as PveWinConditionDto;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PveWinCondition {
    DestroyObjectives,
    Survive,
}

impl PveWinCondition {
    /// `PveWinCondition.valueOf(name)`.
    pub fn value_of(name: &str) -> Option<Self> {
        match name {
            "DestroyObjectives" => Some(Self::DestroyObjectives),
            "Survive" => Some(Self::Survive),
            _ => None,
        }
    }
}

impl From<PveWinCondition> for PveWinConditionDto {
    fn from(win_condition: PveWinCondition) -> Self {
        match win_condition {
            PveWinCondition::DestroyObjectives => PveWinConditionDto::DestroyObjectives,
            PveWinCondition::Survive => PveWinConditionDto::Survive,
        }
    }
}
