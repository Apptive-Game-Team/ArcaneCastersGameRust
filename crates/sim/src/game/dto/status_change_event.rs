use super::Status;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusChangeEvent {
    pub previous: Status,
    pub current: Status,
}
