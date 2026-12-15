//! Muzak Releaser: a Rust rebuild of MorGoTH's MP3Releaser.
//! Scene-style MP3/FLAC/OGG/MPC release creation: tags, file names,
//! .nfo from .skl templates, .sfv and .m3u.

pub mod config;
pub mod dates;
pub mod mpeg;
pub mod release;
pub mod scan;
pub mod skl;
pub mod text;
