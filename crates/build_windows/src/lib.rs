//! The Windows builder: a game packaged as a portable `.zip` archive containing its MSVC executable,
//! `version.json`, and any `videos/` clips.
#![forbid(unsafe_code)]

pub mod archive;
