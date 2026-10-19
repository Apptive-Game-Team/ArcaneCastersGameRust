//! Port of `J/game/domain/object/component/magic/MagicComponent.java`.
//!
//! Java's abstract base only gives `start`, `update` and `onDestroy` empty bodies and takes the
//! game object. [`Component`](crate::game::domain::object::component::Component) already defaults
//! those three, so every magic component implements `Component` directly and this file holds no
//! code.
