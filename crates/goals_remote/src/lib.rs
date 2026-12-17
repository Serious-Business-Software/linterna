//! Design by goals on remote hosts (rule 21): the worker side of the protocol, the frame reader and the SSH
//! executor that drives workers on the owner's hosts.

#![forbid(unsafe_code)]

pub mod frame;
pub mod hosts;
pub mod ssh;
pub mod worker;
