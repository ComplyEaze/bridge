# B0: the cap-raise build (lab PC, 2026-12-06)

Result: **built and checked; no stop.**

- Source: `lab/2026-12-06-cap-raise-build` at `8aab0c8c3f9b3c0a11647d5f1778e6d927f7e693`. It was checked out detached in a separate worktree, with an empty `dist/`.
- Command: `cargo build --locked --release --manifest-path src-tauri/Cargo.toml --bin bridge_mcp`, with `RUSTFLAGS=-C target-feature=+crt-static` (see `build.ps1`; local paths shown as `<worktree>`, `<target>`, `<perl>` and `<build log>`).
- Time (`build-times.txt`): start 2026-12-06T08:11:29Z, end 2026-12-06T08:45:03Z, rc 0, wall 2014.3 s.
- Test-seam check (`check-no-test-seam.txt`): rc 0, "no test-only code in 1 path(s): bridge_mcp.exe".
- Static runtime check (`check-static-runtime.txt`): rc 0, 0 runtime imports, 14 imported DLLs.
- Exe (`exe-SHA256.txt`): `b4d83304bade62349d70a0885366fc596e324e10c2b10f461074a82b2fc12ab3`, 37,539,840 bytes. It reports `bridge-tally` 0.9.0, so its identity is this sha256 alone.
- The client checks this sha256 before each session launch (`r2/s*/client-log.txt`: "exe sha256 b4d83304… ok").

## Files changed for publication
| file | local bytes | local sha256 | committed bytes | committed sha256 |
|---|---:|---|---:|---|
| build.ps1 | 695 | 4febefba8a93156e47ee172f052251e79ca9408c02d87d045c33aefdd29d8d1b | 600 | b7823caddbd5216bfd5fcebda555e1ff2818f5945a1437a5abf140c708b471b7 |
| check-static-runtime.txt | 370 | 66d33c32a74dd153b12bf6156d956664f4b999d58a5790e4ee579090b7e42907 | 355 | f0945a01231467da0407c3ea94702f2a59e343005149623046b1f7ad70e35d3e |

Only local paths were replaced. The build log stays on the lab PC.

## Checked, assumed, not checked
- Checked: rc 0 for the build and both checks; the exe sha256 and size; that the exe is the one each R2 session launched.
- Assumed: none.
- Not checked: the 4 tests that pin 25,000 and fail by design on this commit. They were not run on the lab PC.
