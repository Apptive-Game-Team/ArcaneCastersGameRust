//! Port of `J/game/domain/object/component/mob/simple/Behavior.java`.

use std::rc::Rc;

/// `Behavior.behave()`: one attempt of a timed mob's action; true when it went out.
pub type Behavior = Rc<dyn Fn() -> bool>;
