# Turing for Apple Silicon

Run `scripts/package-turing-mac.sh` from the workspace root on an Apple Silicon Mac with Rust stable via rustup and the Apple command line tools. The script fetches the pinned Zig and Ghostty sources on the first build, uses runtime Metal shaders, and writes an ad-hoc signed app and ZIP to a new directory under Downloads. It does not install a login item or replace an existing app.

Extract the ZIP and open Turing. Press ⌘N to search for Runs, Chart, Health or Terminal. Press ⌘K for commands, ⌘, for settings, and ⌘W to close a pane. Turing restores the layout next time. Use Replay Onboarding in the command palette to revisit setup.

## Connect over Tailscale

Open **Devices** (⌘D). Turing reads the device list from Tailscale on this Mac. Type your remote username in the picker, or leave it blank to use your SSH defaults. For Cthulhu WSL, enter the Linux login and choose **SSH** on the `cthulhu-wsl` row. The terminal uses macOS OpenSSH and shows its prompts. Check the login and access if the connection closes immediately.

Choose **Dashboard** on a device running `turingd` to show that server in Runs, Chart and Health. SSH works independently of the dashboard. Use **Refresh** (⌘R in Devices) after starting a server. Choose a recent batch on the launcher to open its runs and chart together.

On launch, Runs, Chart and Health read from `http://cthulhu-wsl:7878`. The client retries when offline. Set `TURING_TURINGD_URL` when launching the executable to use another server. See [the client contract](../../docs/design/CLIENT-API.md) for the data and terminal protocols.

All terminal panes show the same selected session. Switching devices keeps the other shells available. Choose **This Mac** to return to the local session. If no endpoint is configured, **Start a shell on this Mac** starts the bundled helper in your home directory. Closing a pane detaches the view. Use `exit` in the shell to end the session. The simulated agent board, phone pairing and agent installation are outside this live client.

## Verification

Run these commands from the repository root after building the app.

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo test --locked --release -p turing-ui -p turing-term --features gpui_platform/runtime_shaders
cargo run --locked --release -p turing-ui --features gpui_platform/runtime_shaders,shot -- --workspace-check
```

Set `TURING_CHECK_DASHBOARD` to a device name to exercise dashboard selection during the window check. Screenshot builds also support `--screenshot out.png --view launcher` and `--view devices` using the recorded fixtures.

The window check uses temporary in-memory settings and drives onboarding, search, pane creation, closing and layout restoration. The separate `--live-check` needs a reachable server with a run and chart data. It verifies a snapshot, series decode and streamed updates.
