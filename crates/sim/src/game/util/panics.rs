//! Java isolates failures by catching `RuntimeException` at a few boundaries (object creation,
//! one object's update, one collision pair, one queued action). The port catches the panic at the
//! same boundaries with `catch_unwind`; this helper turns the payload into the log text. No Java
//! file maps here.

use std::any::Any;

/// The message of a panic payload (`panic!("...")` gives a `&str` or a `String`).
pub fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "non-string panic payload".to_owned()
    }
}
