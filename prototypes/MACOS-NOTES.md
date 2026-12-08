# macOS notes (HANDOFF-MACOS step 1)

Machine: nyarlathotep, Apple M4 Pro, macOS 27.2.1. Date: 8 Dec 2026.

## How to build and run on this Mac

```bash
export PATH="$HOME/.cargo/bin:$PATH"   # rustup first: Homebrew's cargo is 1.95
rustup update stable                    # GPUI at Zed 344bcda needs Rust >= 1.100
cargo run --release -p turing-ui --features gpui_platform/runtime_shaders
```

## What broke, and the fix

| Problem | Cause | Fix |
|---|---|---|
| `libghostty-vt requires rustc 1.96` | `/opt/homebrew/bin/cargo` (1.95) is first on PATH | Put `~/.cargo/bin` first |
| `use of unstable library feature trim_prefix_suffix` in `gpui_macros` | Zed `344bcda` pins Rust 1.100.0; rustup had 1.96 | `rustup update stable` (now 1.100.1) |
| `xcrun: unable to find utility "metal"` | Only the Command Line Tools are installed, no Xcode | Build with `--features gpui_platform/runtime_shaders`: shaders compile when the app starts. Installing Xcode removes the need. |
| `gpui_macos was compiled without the font-kit feature, so no text will be rendered` | `turing-ui` turns off GPUI default features and only added Linux ones back | `crates/turing-ui/Cargo.toml` now has a macOS dependency line with `font-kit` (committed) |
| Bench said `platform: linux`, `backend: wgpu/unknown`, `idle_rss_mb: 0` | The labels and RSS only knew Linux and Windows | `main.rs` and `metrics.rs` now report `macos-aarch64`, `metal (gpui_macos)`, and RSS from `ps` |
| `cargo test --workspace` fails in `libghostty-vt-sys` | `crates/turing-term/scripts/build-vt.sh` fetches a Linux Zig only | Not fixed. Cthulhu owns `turing-term`; `turing-ui` does not depend on it. Test with `-p turingd -p turing-ui`. |

`gpu_specs()` returns nothing on macOS, so the adapter shows as `unknown`.

## First real-window numbers (`--bench`, 1440x900, release)

| Run | frame p50 / p99 (ms) | input-to-frame p50 / p99 (ms) | anim dropped | idle RSS |
|---|---|---|---|---|
| before font-kit (no text drawn) | 1.37 / 8.47 | 8.2 / 676 | 3 | not measured |
| 1, with text | 1.63 / 8.40 | 9.3 / 714 | 4 | 221 MB |
| 2, with text | 1.73 / 12.36 | 24.2 / 1925 | 82 | 220 MB |

Display refresh is 120 Hz (interval p50 8.3 ms). Frame time is far inside budget.
Input-to-frame p99 is bad (0.7 to 1.9 s), and run 2 dropped 82 animation frames.
The cause is unknown. Candidates to test: the first-use cost of runtime shader
compilation, and the window losing focus during a run. Retest with Xcode's
build-time shaders before trusting these p99 numbers.

## Not done yet (next steps from the handoff)

2. Connect Runs, Chart, Health to `turingd` at `http://cthulhu-wsl:7878`
   (`/api/snapshot` answered HTTP 200 from this Mac on 8 Dec).
3. Audit must-fixes. 4. Metal port of the blur/transform spike. 5. Terminal pane.
