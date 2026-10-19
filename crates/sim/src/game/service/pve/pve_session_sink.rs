//! Bridge for the `SessionObject` calls the PVE engine makes. No Java file maps here.
//!
//! `PveObjectiveSystem` and `PveScriptSystem` read `getLeftUserId`/`getRightUserId` and call
//! `sendFrameInfo(userId, dto)`. `SessionObject` belongs to the loop track, so the systems write
//! to this trait; the session setup implements it by forwarding to the session object.

use crate::game::dto::pve::pve_objective_dto::PveObjectiveDto;
use crate::game::dto::pve::pve_script_event_dto::PveScriptEventDto;
use crate::game::dto::pve::pve_state_dto::PveStateDto;

pub trait PveSessionSink {
    fn get_left_user_id(&self) -> i64;
    fn get_right_user_id(&self) -> i64;
    /// `sessionObject.sendFrameInfo(userId, objectiveDto)`.
    fn send_objective(&self, user_id: i64, dto: &PveObjectiveDto);
    /// `sessionObject.sendFrameInfo(userId, scriptEventDto)`.
    fn send_script_event(&self, user_id: i64, dto: &PveScriptEventDto);
    /// `sessionObject.sendFrameInfo(userId, stateDto)`.
    fn send_state(&self, user_id: i64, dto: &PveStateDto);
}
