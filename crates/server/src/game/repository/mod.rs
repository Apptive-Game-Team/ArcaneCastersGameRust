//! The simulation's read-only catalogs (`ac-sim` traits) over `ac-data`. Java's
//! `game/repository` package; each adapter drives `ac-data` with `block_on` on the shared runtime
//! handle, so it is called from session and blocking threads only.

pub mod magic_repository;
pub mod pve_scenario_repository;
pub mod tag_repository;
