//! What the app knows and decides, with no operating-system calls.
//!
//! - [`advert`] turns the bytes an earbud broadcasts into readable fields.
//! - [`identity`] checks a broadcast against the owner's keys, when they are set.
//! - [`case`] notices that a charging case says something new, for the log.
//! - [`ears`] works out which buds are worn, also when one of them is behind the times.
//! - [`lid`] turns what two buds say about the lid into single events.
//! - [`models`] is the table of what differs between AirPods, AirPods Max and Beats.
//! - [`tracker`] decides which broadcasts are the owner's pair and merges them.
//! - [`engine`] decides what the app does: popup, connect, hand back, pause.
//! - [`moving`] takes the user's settings along when the app gets another name.
//! - [`names`] shows the pair's name as its owner wrote it.
//! - [`player`] knows whether what plays here plays on the buds.
//! - [`privacy`] keeps personal identifiers out of the logs.
//! - [`stowed`] knows whether both buds lie in the case.
//! - [`turns`] says when the app may take the pair by itself, and when it gives it back.
//! - [`sim`] builds fake broadcasts for tests and the demo mode.

pub mod advert;
pub mod case;
pub mod ears;
pub mod engine;
pub mod identity;
pub mod lid;
pub mod link_state;
pub mod models;
pub mod moving;
pub mod names;
pub mod nearby;
pub mod player;
pub mod privacy;
pub mod quiet;
pub mod sim;
pub mod stowed;
pub mod tracker;
pub mod turns;

/// Milliseconds on any steady clock. The host picks the origin.
pub type Millis = u64;
