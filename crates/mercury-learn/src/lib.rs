// O revisor e o rastreio de mudancas so existem em Unix; no resto ficam stubs, e o
// codigo que so eles usam vira dead_code. Vale apenas fora de Unix.
#![cfg_attr(not(unix), allow(dead_code, unused_imports, unused_variables))]

//! Safe change policy for Mercury Learn. This crate is not connected to the
//! server until the reversible ledger and undo flow are complete.

mod changes;
pub mod checkpoints;
#[cfg(unix)]
pub mod curator;
pub mod metrics;
pub mod pipeline;
pub mod policy;
pub mod reviewer;
pub mod storage;
pub mod transcript;

pub use changes::{review_snapshots, ChangeError, Changes, ReviewSnapshot};
