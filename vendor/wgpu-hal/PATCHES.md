# Local DX12 descriptor-heap lifecycle mitigation candidate

Status: **scoped local mitigation; targeted native, upstream unit and complete
workspace gates passed**. This is not an upstream fix or a claim that the exact temporal
interleaving in the captured failure has been established.

## Provenance

- Crate: `wgpu-hal` 30.0.1, copied from the local crates.io registry source.
- Upstream commit: `40f4a34ebaf56f9a046231f54125ad046239d3f3`.
- Upstream directory: `wgpu-hal`, as recorded in retained `.cargo_vcs_info.json`.
- Original crates.io archive checksum from the workspace lockfile:
  `b6b7fb58561a792bc237628ba0792e332de418fefe145f13b5ed8201e6d52f58`.
- `LICENSE.MIT`, `LICENSE.APACHE`, Cargo metadata and all unrelated source files
  are retained. The global Cargo registry source is not modified.
- Unrelated files matched the registry byte-for-byte at import. Git's ordinary
  text line-ending normalization still applies when storing this source copy.

## Local changes

- `src/dx12/descriptor_heap.rs` (new): a private owning heap wrapper and one shared
  `parking_lot::Mutex<()>`. Creation holds the lock across the complete native
  `CreateDescriptorHeap` call. `Drop` explicitly releases its `ManuallyDrop` COM
  field while holding the same lock; field autodrop after the guard would not be
  sufficient. The wrapper has no `Clone`, `Deref` or ownership-extraction API.
- `src/dx12/mod.rs`: includes the new DX12-only module.
- `src/dx12/descriptor.rs`: routes the three existing heap allocations and owning
  fields (`GeneralHeap`, `FixedSizeHeap`, `CpuHeapInner`) through the wrapper.
- `src/dx12/sampler.rs`: routes the remaining allocation and `SamplerHeap` owner
  through that wrapper.
- `src/dx12/command.rs`: adapts borrowed access and documents why its two short
  native clones cannot perform a final release: `self.shared` retains both
  original owners until those temporary binding arguments have been dropped.

Other backends, allocator policy, descriptor contents, shader compilation,
validation settings, queue submission, and test concurrency are unchanged.

## Scope and evidence limits

The full-memory investigation in the repository's `docs/stability-audit.md` found
a retained, correctly owned descriptor heap absent from the DX12 SDK-layer device
registry. SDK-layer disassembly releases the underlying native heap storage
before removing its address registration. Native-address reuse in that window is
the strongest current hypothesis, not a dynamically proven event sequence.

For the four audited HAL-owned heap paths, the shared lifecycle lock prevents a
heap creation from overlapping another owner's complete synchronous COM release,
including the release/unregister window. Devices and instances must share this
lock because independent HAL devices can refer to the same native device.
Descriptor writes/copies, normal bindings, rendering, submissions and whole
device lifetimes are not serialized. Normal ownership still releases all heaps;
the mitigation does not retain heaps or devices indefinitely.

This scope is not a guarantee for arbitrary foreign DX12 interoperation. External
users of `Device::raw_device`, separately linked copies of the HAL, or native
references retained/released beyond the audited owners do not participate in
this mutex. The observed failing CPU-only heap does not expose an owning COM
reference outside these paths. A complete SDK-layer correction would unregister
before freeing reusable native storage, or make replacement/removal identity-safe.

## Required verification after workspace integration

The first complete gate passes 1558 tests, with no failures and 21 ignored,
including 24 UI groups in 227.97 seconds and the five parallel lifecycle tests in
15.61 seconds (`target/dx12-hal-final-workspace.log`). Fmt, all-target Clippy and
license/source/ban checks pass. Four upstream unit tests pass separately. The
fresh unpatched control also passed once; the preserved native failures show
that this fault is intermittent. Do not replace the bounded ownership argument
with a claim that one green run proves every native/foreign use safe.

Keep the existing native failures as the baseline and preserve their executable,
PDB and dump hashes. Restore the original headless-instance factory before the
candidate run so a previously unsuccessful sharing experiment is not a confound.
Do not disable validation, change backends, serialize the reproducer, add retries
or accept a partial passing run as the complete gate.

From the workspace root on Windows, with the documented FFmpeg SDK environment:

```text
cargo test --manifest-path vendor/wgpu-hal/Cargo.toml --lib --features dx12 --locked --target-dir target/hal-unit-tests
cargo test -p ct-render --test device_lifecycle -- --nocapture
cargo test -p ct-engine --test composition_camera -- --nocapture
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check licenses bans sources
```

The vendored package should be excluded as a workspace member while selected by
the workspace's crates.io patch. Test it explicitly by manifest path; Cargo does
not accept feature selection for an excluded package via `-p`. Keep the
parallel lifecycle, mixed-owner, rendering-content and full workspace checks.
Regenerate the repository's dependency notice through its normal tool as needed.
