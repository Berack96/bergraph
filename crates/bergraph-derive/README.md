# bergraph-derive

[![crates.io](https://img.shields.io/crates/v/bergraph-derive.svg)](https://crates.io/crates/bergraph-derive)
[![docs.rs](https://docs.rs/bergraph-derive/badge.svg)](https://docs.rs/bergraph-derive)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/Berack96/bergraph/blob/main/LICENSE)

Procedural attribute macros for [`bergraph`](https://crates.io/crates/bergraph).

You normally do not depend on this crate directly: enable the `serde` feature on `bergraph` instead.

```bash
cargo add bergraph --features serde
```

## Macro

### `#[serde_feature]`

Conditionally wires `serde` support behind the `serde` feature flag:

- **On a `struct`**: adds `#[derive(serde::Serialize, serde::Deserialize)]` when the `serde` feature is enabled, and leaves the item unchanged otherwise.
- **On a `trait`**: appends `serde::Serialize + serde::de::DeserializeOwned` bounds to the trait's generic type parameters and associated types when `serde` is enabled. Specific parameters or associated types can override their bounds unconditionally with `#[serde_feature(Param = MyBound)]`.

## License

Licensed under the [MIT License](https://github.com/Berack96/bergraph/blob/main/LICENSE).
