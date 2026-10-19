//! Java keys several maps and sets by object identity (`IdentityHashMap`, `Map<Object, ...>`):
//! the temporary element sources of `Element`, the multipliers of `Stat`, the hover locks of
//! `ZPhysics`. [`SourceKey`] is that identity: the address of the source. No Java file maps here.
//!
//! The key does not keep its source alive, where Java's map does. A source must remove its key
//! (as every Java caller already does in `onDestroy` or `expire`) before it is dropped, or a
//! later allocation at the same address could match it.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceKey(usize);

impl SourceKey {
    /// The identity of `source`. For a component, pass the component itself (`self`), never a
    /// temporary.
    pub fn of<T: ?Sized>(source: &T) -> Self {
        SourceKey(source as *const T as *const () as usize)
    }

    /// A key from a number, for sources that are not objects (tests, fixed tags).
    pub const fn from_raw(value: usize) -> Self {
        SourceKey(value)
    }
}
