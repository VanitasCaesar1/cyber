//! The read models the CLI's `brief`, `fleet`, `start` and `view` draw, with
//! no window code; the desktop app that comes with 1.1 reads them too.
//!
//! Each module reads hippo's files and index through `hippo-core` and returns
//! a plain value. Nothing here writes a file, starts a thread or opens a
//! window, so CI builds and tests it on Linux as well as macOS.
//!
//! [`status`] is what the index and the jobs last did, and [`text`] escapes
//! text that comes from files. [`brain`] and [`dreaming`] read the notes and
//! what dreaming did to them; [`digest`] reads a dreaming run's report,
//! [`edition`] makes the day's edition from the rollup, and [`home`] and
//! [`fleet`] the sessions and agents behind it. [`replay`] and
//! [`correction`] are what `start` and `card` replay of a session.
//! [`worddiff`] finds what a dreaming change changed, word by word, and
//! [`night`] is the night's Morning, Brain and Guard.

pub mod brain;
pub mod correction;
pub mod digest;
pub mod dreaming;
pub mod edition;
pub mod fleet;
pub mod home;
pub mod night;
pub mod replay;
pub mod status;
pub mod text;
pub mod worddiff;
