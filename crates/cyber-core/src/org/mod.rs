//! The org brain's shared contracts (`docs/designs/org-contracts.md`): a
//! Rust type for every schema in `contracts/org/schemas/`, the shapes both
//! the hub (TypeScript) and cyber's Rust side read or write.
//!
//! - [`common`]: the checked newtypes every shape uses.
//! - [`record`]: what the hub stores and serves, each with the envelope.
//! - [`wire`]: the bodies `cyber-sync` exchanges with the hub.
//! - [`local`]: the directory, a stream's mirror manifest and an export's
//!   `export.json`.
//! - [`repo`]: [`repo::normalise`], a git `origin` into a [`common::Repo`].
//!
//! Every type refuses unknown fields and `null` for an optional field, and
//! writes optional fields only when present. Parse with [`parse`] or
//! [`from_value`], which also run the checks that span several fields and
//! refuse anything the type would write differently: a number not written
//! as plain digits, an object written as an array. [`parse`] also refuses
//! a repeated key. Plain `serde_json` on these types does none of that.
//! This module does no I/O.

pub mod common;
pub mod local;
pub mod record;
pub mod repo;
pub mod wire;

use std::fmt;

use serde::de::{self, DeserializeOwned, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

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

/// Parses `text` as `T` and runs its checks. A repeated key anywhere in
/// `text` is refused, as the hub refuses it.
pub fn parse<T: Shape>(text: &str) -> Result<T, ContractError> {
    let Strict(value) = serde_json::from_str(text)?;
    from_value(value)
}

/// [`parse`] for a value already read as JSON. A repeated key is already
/// gone from `value`, so it can't be refused here.
pub fn from_value<T: Shape>(value: Value) -> Result<T, ContractError> {
    let parsed: T = serde_json::from_value(value.clone())?;
    parsed.check()?;
    // serde reads a struct from an array, and a count from `1.0` through
    // a float; neither writes back the same, and the schemas refuse both.
    ensure(
        serde_json::to_value(&parsed)? == value,
        "not written as the contract writes it: a number not in plain digits, or an object written as an array",
    )?;
    Ok(parsed)
}

/// A JSON value read with every repeated key refused. `serde_json::Value`
/// keeps the last one, as `JSON.parse` does.
struct Strict(Value);

impl<'de> Deserialize<'de> for Strict {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(StrictVisitor).map(Strict)
    }
}

struct StrictVisitor;

impl<'de> Visitor<'de> for StrictVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
        Ok(Value::Bool(v))
    }

    fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
        Ok(Value::from(v))
    }

    fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
        Ok(Value::from(v))
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Value, E> {
        serde_json::Number::from_f64(v)
            .map(Value::Number)
            .ok_or_else(|| E::custom("not a finite number"))
    }

    fn visit_str<E>(self, v: &str) -> Result<Value, E> {
        Ok(Value::String(v.to_string()))
    }

    fn visit_string<E>(self, v: String) -> Result<Value, E> {
        Ok(Value::String(v))
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut items = Vec::new();
        while let Some(Strict(item)) = seq.next_element()? {
            items.push(item);
        }
        Ok(Value::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut object = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if object.contains_key(&key) {
                return Err(de::Error::custom(format!("repeated key {key:?}")));
            }
            let Strict(item) = map.next_value()?;
            object.insert(key, item);
        }
        Ok(Value::Object(object))
    }
}

/// `Err` with `message` unless `ok`.
pub(crate) fn ensure(ok: bool, message: impl Into<String>) -> Result<(), ContractError> {
    if ok {
        Ok(())
    } else {
        Err(ContractError(message.into()))
    }
}
