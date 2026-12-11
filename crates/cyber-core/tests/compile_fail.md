# What must not compile

Rustdoc runs each block below and passes only when it fails to compile with the error named. `src/lib.rs` includes this file for `cargo test --doc`.

`PersonConfirmed`, the proof that a person answered at a terminal, cannot be cloned or copied, so one answer confirms one action.

```compile_fail,E0277
fn is_clone<T: Clone>() {}
is_clone::<cyber_core::accept::PersonConfirmed>();
```

```compile_fail,E0277
fn is_copy<T: Copy>() {}
is_copy::<cyber_core::accept::PersonConfirmed>();
```

`Redacted` has a private field, so only `redact` makes one and raw transcript text cannot pass as redacted.

```compile_fail,E0423
use cyber_core::redact::Redacted;
let _ = Redacted(String::from("raw transcript text"));
```
