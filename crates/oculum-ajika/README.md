# oculum-ajika — native Ajika cache for fast OCULUM iteration

This crate is the **native-only** development companion that uses
[`rust-glancer/ajika`](https://github.com/rust-glancer/ajika) (v0.2.1, git pinned
`90233b35a15e49cf0b80b671b9e7c01af4e99f99`) to memoize OCULUM scenario/optics computations with a
persistent redb-backed cache.

Why native-only? Ajika 0.2.1 does not compile for `wasm32-unknown-unknown` today:
`ajika_storage/src/transaction/mod.rs` calls Unix `std::os::unix::fs::FileExt::read_exact_at`
unconditionally (and `getrandom` additionally needs the `wasm_js` feature on wasm). Patching
upstream storage was out of scope; the browser app instead uses Rune `Pixels` caches and dirty
flags. See ADR-015 in `docs/03-plan/01-decisions.md`.

## Queries and inputs

- Inputs: `VisionInput { scenario, t_milli, aura, scen_eye, eye, fov }` and
  `OpticsInput { axial_micro_mm, accommodation_permille, light_permille }`.
- `scenario_info` reads scenario id / clock, returns static metadata + current time label.
- `frame_report` depends on `scenario_info` + input fields, builds the scenario frame with
  `oculum-vision` and computes OD/OS/OU metrics, the number of overlays of the 3D views and the
  caption.
- `compact_metrics` is a consumer query deriving a small metric vector from `frame_report`.
- `optics_report` computes the 17-ray exact trace and the readouts of the same schematic eye.

## Usage

```bash
cargo run -p oculum-ajika -- frame baseline 2026
cargo run -p oculum-ajika -- frame baseline 2018
cargo run -p oculum-ajika -- frame migraine-aura 1080 tia OS
cargo run -p oculum-ajika -- optics 25.3 0 0.68
cargo run -p oculum-ajika -- suite
cargo run -p oculum-ajika -- bench
cargo run -p oculum-ajika -- --memory frame baseline 2026   # in-memory cache
```

The persistent cache lives at `.ajika-cache/oculum-ajika/` (git-ignored) and starts afresh after
every build, because Ajika cannot see edits in the engine crates. Repeated calls with the
same inputs validate/reuse stored records and execute zero queries; changing only the clock or eye
reuses `scenario_info` and invalidates the frame/metrics queries that read the changed fields.
