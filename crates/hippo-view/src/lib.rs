//! The read models the CLI's `brief`, `fleet`, `start`, `card` and `view`
//! draw, with no window code.
//!
//! Each module reads hippo's files and index through `hippo-core` and returns
//! a plain value. Nothing here writes a file, starts a thread or opens a
//! window, so CI builds and tests it on Linux as well as macOS.
//!
//! [`status`] is what the index and the jobs last did, and [`text`] escapes
//! text that comes from files. [`brain`] and [`dreaming`] read the notes and
//! what dreaming did to them; [`digest`] reads a dreaming run's report.
//! [`fleet`] is the sessions and agents running now, [`home`] decides when a
//! stopped session's work carried on, and [`edition`] makes plain text from
//! Markdown. [`replay`] and [`correction`] are what `start` and `card` replay
//! of a session.
//! [`delivery`] is which hooks reach which agents, and the hook gaps.
//! [`worddiff`] finds what a dreaming change changed, word by word, and
//! [`night`] is the night's Morning, Brain and Guard.

pub mod brain;
pub mod correction;
pub mod delivery;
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
