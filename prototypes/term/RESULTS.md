# prototypes/term — results (7 Dec 2026, overnight)

H4 item 2: checkpoint 0.1 (terminal part) and spike 0.3. libghostty-vt on aarch64, the `turingd` pty daemon,
and a wgpu terminal pane with mosh-style predictive echo.

## Start it

```sh
cd ~/code/research/Turing/prototypes/term
./run.sh                    # starts turingd if it isn't running, then opens the pane (WSLg)
./run.sh --delay-ms 80      # add 80 ms round trip so you can feel echo on vs off
./run-windows.sh            # same pane as a native Windows-on-Arm .exe, talking to turingd in WSL
./bench.sh                  # every measurement, one command (~5 min); --quick = no display needed
```

Keys in the pane: **F2** echo on/off, **F3 / F4** delay −20 / +20 ms, **F5** smooth / block cursor.
The badge at the top right shows `echo on · +80 ms`. Predicted characters are underlined in yellow
until the daemon's bytes confirm them.

From a fresh clone: `scripts/build-vt.sh` (fetches Zig 0.17.0 into `~/.local/opt`, the two official
libghostty-vt 1.0.2 tarballs into `.deps/`, checks their SHA-256, builds, runs the tests).
`run.sh` calls it if the binaries are missing.

## What was built

| Part | Status |
|---|---|
| libghostty-vt `vt-1.0.2` on aarch64 Linux, Zig 0.17.0 | **works**. Built from the official release tarball plus its `-deps` tarball (offline `zig build --system`), SHA-256 pinned in `scripts/build-vt.sh`. |
| Rust bindings | **libghostty-rs master @ `89a9fb1`** (git dep). It already pins `vt-1.0.2`; crates.io 0.2.2 lags the 1.0 ABI. No own bindgen needed. |
| libghostty-vt for **aarch64-windows** | **works**: Zig cross-compiles it through the `aarch64-pc-windows-gnullvm` target (coordinator's llvm-mingw). |
| Tests (`cargo test --release`, 7 pass) | feed bytes → read cells, colours (Kanagawa palette), bold/underline, cursor; wide chars; alt screen; snapshot round trip cell-exact; 4 predictive-echo logic tests. |
| `turingd` | **works**. Owns a pty running `$SHELL`, feeds its own libghostty-vt terminal (the truth), 8 MiB byte ring, answers terminal queries (DA, XTVERSION, size reports; only the daemon has a pty-write handler). |
| `termpane` client | **works offscreen and headless**; the windowed path compiles and starts but could not be seen tonight (see Problems). wgpu + R8 glyph atlas (fontdue, JetBrains Mono embedded), one instanced quad pipeline, rounded pane `#1e1c1c` on `#0e0d0d`, focus edge `#c8c093`, Kanagawa Dragon palette. Own libghostty-vt fed the same bytes; libghostty key encoder for input. |
| Predictive echo (mosh-style) | **works** (see numbers). F2 toggle + badge. Underlined until confirmed; rolled back on mismatch. |
| Latency knob | `--delay-ms N` + F3/F4 live. N is **added round-trip time**: N/2 on each direction. |
| Smooth cursor (D9 bonus) | lead point eases with τ 26 ms; hollow cursor when unfocused. No trail. |
| Windows client | builds; **attached to turingd in WSL over 127.0.0.1** (NAT mode localhost forwarding works, no config change), read the token through `\\wsl.localhost\Ubuntu\...`, decoded the Linux daemon's snapshot with the Windows-built lib. |
| Screenshot | `results/termpane-offscreen.png` (offscreen render, `ls --color` in the pane). |

### Security (turingd)
- Listens on **127.0.0.1 only** (ephemeral port; `ss -ltnp` showed `127.0.0.1:<port>`).
- Random 256-bit token from `/dev/urandom`, written to `~/.local/state/turing/turingd.token`
  (dir 0700, file 0600, `port=`, `token=`, `pid=`). First frame must be `HELLO` with the token
  (constant-time compare) within 5 s, else the connection is dropped and logged.
- I used `~/.local/state/turing/` rather than `$XDG_RUNTIME_DIR`: in WSLg that is `/mnt/wslg/runtime-dir`
  (mode 777, shared with the compositor), and the Windows client can reach the home path.
- Nothing listens on other interfaces; no Tailscale or networking config was touched.

### Protocol (src/proto.rs)
Frames `[kind u8][len u32][payload]` over TCP. Attach: `HELLO(token, cols, rows, resume_seq)` →
`SNAPSHOT(seq, cols, rows, libghostty-vt snapshot)` then live `OUTPUT(seq_start, bytes)`; or, if
`resume_seq` is still in the ring, `REPLAY` + the bytes from there (bounded replay, used when the
same client process reconnects). Resizes are applied by the daemon and sent back in-band (`SIZE`),
so every terminal reflows at the same byte. `ECHO_ACK(n)` is sent in-band once input `n` has been
in the pty for 50 ms (mosh's ECHO_TIMEOUT). The snapshot format is outside the ABI promise, so both
sides must use the same libghostty-vt build (they do: one pinned version).

### Predictive echo rules (src/predict.rs)
- Printable key with no Ctrl/Alt/Super → drawn at the predicted cursor at once, underlined.
- Confirmed (removed, real cell shows) as soon as the client's terminal shows the same text there.
- If the daemon acks that input (50 ms in the pty) and the cell still differs → roll back all predictions.
- No predictions on the alternate screen, when the cursor is hidden, at the right edge (no wrap guessing),
  or after a control key (Enter, arrows, Tab, Esc, Ctrl-x) until the daemon acks it.
- Backspace is predicted only over our own unconfirmed prediction on the same line.
- Unlike mosh, there is no adaptive "only show when RTT is high" mode: F2 on means always predict.

## Numbers

Machine was busy (load average ~14 from other prototype builds), so treat these as noisy; the
coordinator re-runs on a quiet machine.

### Keystroke → glyph latency (`scripts/latency-bench.sh`)
Keys are injected through the client's own key path (`handle_key`, same as a winit key event:
libghostty key encoder → prediction → network), 30 keys per burst at 70 ms, 2 bursts per row (n = 60).
Time = injection → end of the first frame whose content shows that glyph at its cell. Excludes the OS
input path, the compositor and scan-out (unknown, not measured).

**WSL client, offscreen on the GPU** (GL → Mesa d3d12 → RTX Spark; "frame done" = GPU finished,
no vsync wait) — `results/bench-wsl-offscreen-gpu.json`:

| echo | added RTT | p50 ms | p95 ms | max ms | rollbacks |
|---|---|---|---|---|---|
| off | 0 | 9.6 | 14.8 | 15.3 | 0 |
| **on** | 0 | **5.5** | 8.2 | 10.3 | 0 |
| off | 50 | 58.8 | 71.2 | 97.0 | 0 |
| **on** | 50 | **5.4** | 7.7 | 8.4 | 0 |
| off | 100 | 110.6 | 118.9 | 138.3 | 0 |
| **on** | 100 | **5.5** | 7.7 | 9.8 | 0 |

frame_ms (CPU build + submit + GPU wait) p50 3.9, p99 15.3. **Budget ≤ 16 ms with echo: met** (max 10.3 ms),
and with echo on the latency no longer depends on the round trip. With a 60 Hz vsync'd window, add up
to one frame (≤ 16.7 ms) for the wait to the next present — the windowed number is still unknown.

**Native Windows client, offscreen** (Vulkan, RTX Spark, driver 621.40; turingd in WSL over 127.0.0.1)
— `results/bench-windows-offscreen-gpu.json`. p50 off/on: 3.4 / 2.7 ms at +0, 55.2 / 3.5 at +50,
131.4 / 2.4 at +100. **p95 tails of 40–220 ms are not meaningful**: Owen's Windows session was
disconnected tonight (the coordinator measured presents only every ~113 ms), and frame_ms p99 was 87 ms.
The p50s suggest Windows→WSL localhost plus bash echo is ~1–3 ms.

### Reconnect test (`scripts/reconnect-test.sh --headless`) — all **PASS**
Client A types a command, is `kill -9`ed in the middle of the output, client B attaches (snapshot +
live bytes, still mid-output), waits for 1.5 s of quiet, dumps its screen; `turingd --dump` dumps the
daemon's. Compared cell for cell (text, fg, bg, bold, underline, cursor, alt-screen flag, size):

| case | A killed at daemon byte | B snapshot at byte | final byte | attach (connect → snapshot decoded) | result |
|---|---|---|---|---|---|
| `seq 1 200000` | 653,942 | 761,432 | 1,488,954 | 1.6 ms | PASS |
| colour flood (20k SGR-coloured numbers) | 187,384 | 199,339 | 300,129 | 3.6 ms | PASS |
| alt-screen app (`?1049h`, cursor addressing, bold; 60k updates) | 201,374 | 229,110 | 1,709,912 | 1.7 ms | PASS |

An earlier run (shorter alt-screen case) also passed all three. In every case B attached mid-output.

B is the same client code without a window (`--headless`). The GPU-window version
(`scripts/reconnect-test.sh` with no flag) is in `bench.sh` for the morning. D10 budget "reconnect to a
usable view < 1 s": attach is 1–18 ms here plus one frame.

### Other
- libghostty-vt throughput (`examples/scrollperf.rs`): 200,000 lines (`seq`) in 6.5 ms, ReleaseFast.
- Release build, 6 jobs: first build 4 m 48 s (incl. libghostty-vt + Zig deps); clean rebuild of the
  workspace after the optimize fix 1 m 43 s. Windows cross build 1 m 10 s (after deps).
- Binary size, stripped: `termpane` 10.8 MB (font embedded), `turingd` 2.8 MB (Linux aarch64).
- WASM: not attempted.

## Exact commands used tonight

```sh
scripts/build-vt.sh                                                     # build + 7 tests
scripts/latency-bench.sh results/bench-wsl-offscreen-gpu.json --offscreen
scripts/latency-bench.sh results/bench-windows-offscreen-gpu.json --windows --offscreen
scripts/reconnect-test.sh --headless
source ../windows-env.sh && cargo build --release --target aarch64-pc-windows-gnullvm --bin termpane
```

## Problems, failures, unknowns

1. **No windowed numbers tonight.** WSLg's compositor kept restarting (socket recreated every ~105 s;
   connects hung or were reset) and Owen's Windows session was disconnected, so no window could present.
   I made the harness run without trusting the display (`--offscreen`: render to a texture, time to the
   GPU-finished frame that contains the glyph; `--headless`: no GPU). **Window present latency, vsync
   and no-vsync, are unknown.** `./bench.sh` measures them in the morning with Owen connected.
2. **Big gotcha found and fixed:** with `debug = 1` in the release profile, cargo sets `DEBUG=true` for
   build scripts, and libghostty-vt-sys then builds Zig **Debug**: `vt_write` was ~10,000x slower
   (5,000 lines took 7.5 s; `turingd` pegged a core and the first reconnect test timed out).
   `.cargo/config.toml` now sets `LIBGHOSTTY_VT_SYS_OPTIMIZE=ReleaseFast`. Worth an upstream issue
   on libghostty-rs (not filed: this repo's rule is no pushes, and it's another project).
3. **Windows .exe hangs on exit** after a bench (stuck in process teardown, probably the GPU driver's DLL
   detach). Two `termpane*.exe` processes are left in a state `taskkill /F` can't end ("no running
   instance"); they hold their files, so scripts copy the .exe under a versioned name. I added a
   `TerminateProcess` exit, but couldn't verify it tonight. They may clear when the session reconnects
   (unknown).
4. Renderer limits (spike): first codepoint of a grapheme only, no shaping, ligatures or colour emoji;
   bold uses the regular face; no scrollback view, selection or mouse; glyph atlas never evicts.
5. Key input: physical-key mapping via winit + libghostty encoder (Kitty/app-cursor modes follow the
   terminal). IME, dead keys and non-US layouts: unknown, untested.
6. Prediction: no wrap prediction; no mosh-style adaptive display; ack grace fixed at 50 ms.
7. One client size wins: the last client to resize sets the pty size (fine for one pane).
8. `turingd` is a spike: one pty, no auth rotation, no TLS (loopback only), token file removed on clean
   exit only.

## Files
- `src/proto.rs` wire protocol + token file; `src/vt.rs` theme, screen reader, cell dump;
  `src/predict.rs` predictive echo; `src/net.rs` client connection + latency knob + reconnect.
- `src/bin/turingd.rs` daemon; `src/bin/termpane.rs` client (window, `--offscreen`, `--headless`, `--bench`, `--test-dump`, `--screenshot`).
- `scripts/build-vt.sh`, `scripts/latency-bench.sh`, `scripts/reconnect-test.sh`, `bench.sh`, `run.sh`, `run-windows.sh`.
