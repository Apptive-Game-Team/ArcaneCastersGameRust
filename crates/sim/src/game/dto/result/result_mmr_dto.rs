/// In-process value; never serialized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResultMmrDto {
    pub last_left_mmr: i16,
    pub last_right_mmr: i16,
    pub new_left_mmr: i16,
    pub new_right_mmr: i16,
}
