// The settings model only needs the shared host's local save routine.
extern crate self as pulse_ui;
pub mod store;
pub use store::save;
pub mod desktop;
pub mod icons;
#[path = r"..\..\..\src\model.rs"]
pub mod model;
pub mod shell;
pub mod strip;
