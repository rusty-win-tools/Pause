pub mod store;

pub mod schedule {
    // The classic scheduler's only UI dependency is staged preferences storage.
    use crate::store as pulse_ui;
    include!(r"..\..\..\src\schedule.rs");
}

#[path = r"..\..\..\src\signals.rs"]
pub mod signals;
