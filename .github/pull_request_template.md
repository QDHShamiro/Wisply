## What changed and why

## How I checked it

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `wisply selftest`
- [ ] New numbers in the README come from `wisply bench`, `wisply bench stack` or `wisply selftest`
