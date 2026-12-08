//! Replay Soroban contract traffic under two host versions or two sets of
//! network settings, and diff the outcome.
//!
//! The engine is read-only: it never signs or submits a transaction.
//!
//! ```no_run
//! use forkast_engine::{replay, ReplayPlan, RpcSource};
//!
//! let source = RpcSource::new("https://your-rpc.example");
//! let plan = ReplayPlan {
//!     contracts: vec!["CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC".parse().unwrap()],
//!     ledgers: Some(100..=200),
//!     ..ReplayPlan::default()
//! };
//! let report = replay(&plan, &source)?;
//! println!("{} calls changed", report.summary.changed);
//! # Ok::<(), forkast_engine::Error>(())
//! ```

mod diff;
mod error;
pub mod exec;
pub mod history;
mod replay;
mod report;
mod settings;
pub mod source;
pub mod state;

pub use error::{Error, Result};
pub use exec::{host_version, SUPPORTED_PROTOCOLS};
pub use replay::{replay, replay_recording, replay_with, Progress, ReplayPlan, DEFAULT_MAX_TXS};
pub use report::{
    CallDiff, Change, LedgerSpan, Report, Summary, Target, Unreliable, REPORT_FORMAT,
};
pub use settings::{NetworkSettings, SettingsOverride};
pub use source::{Bundle, DataLakeSource, FileSource, HistorySource, RpcSource};
pub use stellar_xdr::{ContractId, Hash};
