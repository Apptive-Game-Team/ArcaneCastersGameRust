use super::input_result_code::InputResultCode;
use crate::game::dto::Master;

/// In-process event; never serialized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputHandleEvent {
    pub master: Master,
    pub result_code: InputResultCode,
    pub magic_id: i64,
}

impl InputHandleEvent {
    pub fn fail(master: Master, result_code: InputResultCode) -> Self {
        Self {
            master,
            result_code,
            magic_id: -1,
        }
    }
}
