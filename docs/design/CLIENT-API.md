# How the client talks to Cthulhu (8 Dec 2026)

The Mac app (`crates/turing-ui`) is a client. (ADR 0013 adds a small server on the Mac that keeps running when the app is closed; it reads the same API below.) Everything it shows comes from
daemons on Cthulhu (ADR 0012, decisions 4 and 5). This page says which daemon, which
port, and how to reach it from the Mac **without exposing anything new**.

## 1. Data: `turingd` on port 7878 (read-only, tailnet)

- **What:** runs, batches, metrics, clips, logs, machine health. It is the Run
  Viewer's API, now in `crates/turingd`. The full contract is
  `crates/turingd/SPEC.md` §8 (routes and WebSocket messages) and §7 (run states).
- **Where:** `http://cthulhu-wsl:7878`. It listens on 127.0.0.1 and on the
  Tailscale address only, never 0.0.0.0.
- **Guard:** the `Host` header must be `cthulhu-wsl`, `cthulhu`, a `*.ts.net` name of
  those, the tailnet IP, or localhost. A native client sends `Host: cthulhu-wsl:7878`,
  which passes. The API has no write routes.
- **What the client uses first:**

  | Need | Call |
  |---|---|
  | Runs list, batches, machine now + last 10 min | `GET /api/snapshot` |
  | Chart for one run | `GET /api/runs/<id>/series.bin` (a 4-byte length, a JSON header `[{key,n,offset}]`, then f64 little-endian arrays; NaN = missing) |
  | Live updates | `WS /ws`: `hello`, `sys` every 1 s, `run`, `batch`, `pt`, `clip`, `log`, `proc`, `ev`. Each has `seq`. Resume with `{"t":"resume","seq":n}`. |
  | Log backscroll | `GET /api/runs/<id>/log?file=&before=&limit=` |
  | Config / State pane | `GET /api/runs/<id>/config` |
  | Health pane history | `GET /api/sys?from=&to=` |

- **Today:** the live copy still runs from `~/code/research/world-models-job-viewer`
  (tmux `runviewer`). `turingd` from this workspace is the same code under a new
  name. It replaces that copy once it has been checked on Cthulhu. The port and
  API stay the same, so the client doesn't care which one is running.

## 2. Terminal and agents: `turing-ptyd` (127.0.0.1 + token, SSH tunnel)

- **What:** shells and agent CLIs, with predictive echo. Wire format:
  `crates/turing-term/src/proto.rs`. Client side: `net.rs`, `predict.rs`, `vt.rs`.
- **Where:** 127.0.0.1 only, on Cthulhu. The token is in
  `~/.local/state/turing/turingd.token` (mode 0600). It holds the port and the
  secret.
- **From the Mac:**
  - Start the daemon on a fixed port: `turing-ptyd --port 7400`.
  - Forward that port over Tailscale:

    ```bash
    ssh -N -L 7400:127.0.0.1:7400 cthulhu-wsl
    ```

  - Fetch the token once over the same SSH connection, and store it in the macOS
    Keychain:

    ```bash
    ssh cthulhu-wsl cat ~/.local/state/turing/turingd.token
    ```

  - The client then connects to `127.0.0.1:7400` with that token.
- **Unknown:** whether the Mac already has SSH access to `cthulhu-wsl`. Check with
  `ssh cthulhu-wsl true`. Setting it up is Owen's call. It touches SSH config, which
  Cthulhu's rules say agents must not change.

## 3. Writes (later: actions, gates, the loop)

Every UI control becomes an action (DESIGN.md D2), and actions are writes. They go
over the same token-checked 127.0.0.1 channel as §2, never the tailnet port. This
arrives with the op log (BUILD-PLAN step 3, DESIGN.md Appendix A7).
