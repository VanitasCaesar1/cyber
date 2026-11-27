//! The org brain's shared contracts (`docs/designs/org-contracts.md`): a
//! Rust type for every schema in `contracts/org/schemas/`, the shapes both
//! the hub (TypeScript) and hippo's Rust side read or write.
//!
//! - [`common`]: the checked newtypes every shape uses.
//! - [`record`]: what the hub stores and serves, each with the envelope.
//! - [`wire`]: the bodies `hippo-sync` exchanges with the hub.
//! - [`local`]: the directory, a stream's mirror manifest and an export's
//!   `export.json`.
//! - [`repo`]: [`repo::normalise`], a git `origin` into a [`common::Repo`].
//!
//! Every type refuses unknown fields and `null` for an optional field, and
//! writes optional fields only when present. Parse with [`parse`] or
//! [`from_value`], which also run the checks that span several fields.
//! This module does no I/O.

pub mod common;
pub mod local;
pub mod record;
pub mod repo;
pub mod wire;

use std::fmt;

use serde::de::DeserializeOwned;
use serde::Serialize;

/// The hub API version these types describe (`contracts/org/api.json`).
pub const API: u32 = 1;

/// A value that does not fit its contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractError(pub String);

impl fmt::Display for ContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ContractError {}

impl From<serde_json::Error> for ContractError {
    fn from(e: serde_json::Error) -> Self {
        ContractError(e.to_string())
    }
}

/// A contract shape: serde does the field-level checks, [`Shape::check`]
/// the ones that span several fields.
pub trait Shape: Serialize + DeserializeOwned {
    /// Checks that span several fields. The default has none.
    fn check(&self) -> Result<(), ContractError> {
        Ok(())
    }
}

/// Parses `text` as `T` and runs its checks.
pub fn parse<T: Shape>(text: &str) -> Result<T, ContractError> {
    let value: T = serde_json::from_str(text)?;
    value.check()?;
    Ok(value)
}

/// [`parse`] for a value already read as JSON.
pub fn from_value<T: Shape>(value: serde_json::Value) -> Result<T, ContractError> {
    let value: T = serde_json::from_value(value)?;
    value.check()?;
    Ok(value)
}

/// `Err` with `message` unless `ok`.
pub(crate) fn ensure(ok: bool, message: impl Into<String>) -> Result<(), ContractError> {
    if ok {
        Ok(())
    } else {
        Err(ContractError(message.into()))
    }
}
