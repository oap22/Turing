//! 2 s process collector (SPEC section 7.5).
//!
//! Reads `/proc` directly (zero `smaps_rollup`, zero lock calls). Maps `train.py`, `job.sh`,
//! `queue.sh`, and scorers to runs/batches, walks child PIDs recursively for CPU % and
//! `RssAnon` private RAM, and checks held locks via `/proc/<pid>/fd` readlink.

use crate::adapters::{LiveProcInfo, ProcRole};
use crate::fsread;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy)]
struct RawProc {
    pid: u32,
    ppid: u32,
    is_tmux: bool,
    cpu_ticks: u64,
    threads: u32,
}

#[derive(Debug, Clone)]
struct CachedProcMeta {
    starttime: u64,
    comm: String,
    argv: Vec<String>,
    classified: Option<(ProcRole, Option<PathBuf>, Option<PathBuf>, Option<String>, Option<String>)>,
    trainer_verified: bool,
    cwd: Option<PathBuf>,
}

pub struct ProcessCollector {
    prev_ticks: HashMap<u32, u64>,
    prev_run_ts: HashMap<u32, f64>,
    clk_tck: f64,
    stat_buf: [u8; 1024],
    status_raw: [u8; 2048],
    ignored_pids: HashSet<u32>,
    child_worker_pids: HashMap<u32, PathBuf>,
    proc_cache: HashMap<u32, CachedProcMeta>,
    procs_scratch: HashMap<u32, RawProc>,
    children_scratch: HashMap<u32, Vec<u32>>,
    seen_scratch: HashSet<u32>,
    tracked_scratch: HashSet<u32>,
    path_scratch: String,
    last_full_refresh: f64,
    last_sub_rss_ts: f64,
}

impl ProcessCollector {
    pub fn new() -> Self {
        let tck = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        Self {
            prev_ticks: HashMap::with_capacity(128),
            prev_run_ts: HashMap::with_capacity(16),
            clk_tck: if tck > 0 { tck as f64 } else { 100.0 },
            stat_buf: [0u8; 1024],
            status_raw: [0u8; 2048],
            ignored_pids: HashSet::with_capacity(512),
            child_worker_pids: HashMap::with_capacity(128),
            proc_cache: HashMap::with_capacity(128),
            procs_scratch: HashMap::with_capacity(128),
            children_scratch: HashMap::with_capacity(64),
            seen_scratch: HashSet::with_capacity(512),
            tracked_scratch: HashSet::with_capacity(128),
            path_scratch: String::with_capacity(64),
            last_full_refresh: 0.0,
            last_sub_rss_ts: 0.0,
        }
    }

    pub fn scan(&mut self, ts: f64, collect_rss: bool, subscribed_logdirs: &HashSet<PathBuf>) -> (Vec<LiveProcInfo>, HashSet<PathBuf>) {
        // Refresh ignored PID cache every 600 s (exited PIDs are already pruned every 2 s via seen_pids)
        if ts - self.last_full_refresh >= 600.0 {
            self.ignored_pids.clear();
            self.last_full_refresh = ts;
        }
        let sub_rss_due = !subscribed_logdirs.is_empty() && (ts - self.last_sub_rss_ts >= 4.0);
        if sub_rss_due {
            self.last_sub_rss_ts = ts;
        }

        self.procs_scratch.clear();
        for v in self.children_scratch.values_mut() {
            v.clear();
        }
        self.seen_scratch.clear();
        self.tracked_scratch.clear();

        // Zero-allocation /proc scan via libc::opendir/readdir (avoids ~400 OsString/PathBuf allocs per tick!)
        let dirp = unsafe { libc::opendir(b"/proc\0".as_ptr() as *const libc::c_char) };
        if dirp.is_null() {
            return (Vec::new(), HashSet::new());
        }
        struct DirGuard(*mut libc::DIR);
        impl Drop for DirGuard {
            fn drop(&mut self) {
                unsafe { libc::closedir(self.0) };
            }
        }
        let _dir_guard = DirGuard(dirp);

        loop {
            let ent = unsafe { libc::readdir(dirp) };
            if ent.is_null() {
                break;
            }
            let d_name_ptr = unsafe { (*ent).d_name.as_ptr() };
            let name_bytes = unsafe { std::ffi::CStr::from_ptr(d_name_ptr).to_bytes() };
            if name_bytes.is_empty() || !name_bytes[0].is_ascii_digit() {
                continue;
            }
            let mut pid: u32 = 0;
            let mut all_digits = true;
            for &b in name_bytes {
                if b.is_ascii_digit() {
                    pid = pid.saturating_mul(10).saturating_add((b - b'0') as u32);
                } else {
                    all_digits = false;
                    break;
                }
            }
            if !all_digits || pid == 0 {
                continue;
            }
            self.seen_scratch.insert(pid);
            if self.ignored_pids.contains(&pid) {
                continue;
            }
            // On non-5s ticks, skip reading /proc/<child>/stat for gym/dataloader child workers
            // whose parent trainer is not being actively watched by a WS client (14x fewer /proc opens!).
            if !collect_rss {
                if let Some(parent_ld) = self.child_worker_pids.get(&pid) {
                    if !subscribed_logdirs.contains(parent_ld) {
                        continue;
                    }
                }
            }
            let Ok(pid_str) = std::str::from_utf8(name_bytes) else {
                continue;
            };
            self.path_scratch.clear();
            self.path_scratch.push_str("/proc/");
            self.path_scratch.push_str(pid_str);
            self.path_scratch.push_str("/stat");
            let Ok(mut f) = File::open(&self.path_scratch) else {
                continue;
            };
            let Ok(n) = f.read(&mut self.stat_buf) else {
                continue;
            };
            let Ok(stat_str) = std::str::from_utf8(&self.stat_buf[..n]) else {
                continue;
            };
            let Some((comm, ppid, utime, stime, threads, starttime)) = parse_proc_stat(stat_str) else {
                continue;
            };

            let cache_hit = self
                .proc_cache
                .get(&pid)
                .map(|c| c.starttime == starttime && c.comm == comm)
                .unwrap_or(false);

            if !cache_hit {
                let is_candidate = comm.starts_with("python")
                    || comm == "bash"
                    || comm == "sh"
                    || comm == "dash"
                    || comm.starts_with("tmux");
                let argv = if is_candidate {
                    self.path_scratch.clear();
                    self.path_scratch.push_str("/proc/");
                    self.path_scratch.push_str(pid_str);
                    self.path_scratch.push_str("/cmdline");
                    read_cmdline(Path::new(&self.path_scratch))
                } else {
                    Vec::new()
                };
                let classified = if argv.is_empty() {
                    None
                } else {
                    classify_argv(&argv)
                };
                let cwd = if matches!(classified, Some((ProcRole::QueueShell, ..))) {
                    self.path_scratch.clear();
                    self.path_scratch.push_str("/proc/");
                    self.path_scratch.push_str(pid_str);
                    self.path_scratch.push_str("/cwd");
                    fs::read_link(&self.path_scratch).ok()
                } else {
                    None
                };
                self.proc_cache.insert(
                    pid,
                    CachedProcMeta {
                        starttime,
                        comm: comm.to_string(),
                        argv,
                        classified,
                        trainer_verified: false,
                        cwd,
                    },
                );
            }

            self.procs_scratch.insert(
                pid,
                RawProc {
                    pid,
                    ppid,
                    is_tmux: comm.starts_with("tmux"),
                    cpu_ticks: utime.saturating_add(stime),
                    threads,
                },
            );
            self.children_scratch.entry(ppid).or_default().push(pid);
        }

        // Remove exited PIDs from caches so recycled PIDs are always inspected fresh
        let seen = &self.seen_scratch;
        self.ignored_pids.retain(|p| seen.contains(p));
        self.child_worker_pids.retain(|p, _| seen.contains(p));
        self.proc_cache.retain(|p, _| seen.contains(p));
        self.prev_run_ts.retain(|p, _| seen.contains(p));
        self.children_scratch.retain(|p, v| !v.is_empty() && (seen.contains(p) || *p == 0));

        let mut results: Vec<LiveProcInfo> = Vec::new();
        let mut held_locks: HashSet<PathBuf> = HashSet::new();

        // Copy lightweight Copy RawProc values for matched roles only
        let matched_pids: Vec<RawProc> = self
            .procs_scratch
            .values()
            .filter(|rp| {
                self.proc_cache
                    .get(&rp.pid)
                    .map(|m| m.classified.is_some())
                    .unwrap_or(false)
            })
            .copied()
            .collect();

        for rp in matched_pids {
            let Some(meta) = self.proc_cache.get(&rp.pid) else {
                continue;
            };
            let Some((role, mut logdir, mut batch_root, mut run_name, scoring_stage)) =
                meta.classified.clone()
            else {
                continue;
            };
            let cached_cwd = meta.cwd.clone();
            let already_verified = meta.trainer_verified;

            // For queue.sh, batch_root is its cwd!
            if role == ProcRole::QueueShell {
                if let Some(cwd) = cached_cwd {
                    batch_root = Some(cwd);
                }
            }
            // For job.sh only, check fd 8/9 (locks/<name>.lock) with a single readlink
            if role == ProcRole::JobShell {
                let lock_paths = scan_job_lock_fds(rp.pid);
                for lp in &lock_paths {
                    held_locks.insert(lp.clone());
                    if batch_root.is_none() {
                        if let Some(parent) = lp.parent() {
                            if parent.file_name().and_then(|s| s.to_str()) == Some("locks") {
                                if let Some(br) = parent.parent() {
                                    batch_root = Some(br.to_path_buf());
                                }
                            }
                        }
                    }
                }
            }

            if role == ProcRole::Trainer {
                if let Some(ref ld) = logdir {
                    if !already_verified {
                        match trainer_pid_check(ld, rp.pid) {
                            TrainerPidCheck::Mismatch => continue,
                            TrainerPidCheck::Verified => {
                                if let Some(m) = self.proc_cache.get_mut(&rp.pid) {
                                    m.trainer_verified = true;
                                }
                            }
                            TrainerPidCheck::Starting => {}
                        }
                    }
                    if batch_root.is_none() {
                        batch_root = ld.parent().and_then(|p| p.parent()).map(Path::to_path_buf);
                    }
                    if run_name.is_none() {
                        run_name = ld.file_name().map(|s| s.to_string_lossy().into_owned());
                    }
                }
            }

            // Only Trainers and Scorers need recursive subtree CPU % + RssAnon!
            // Skipping subtree walks on QueueShell/JobShell avoids 3x duplicate /proc/<pid>/status reads!
            let mut cpu_pct = 0.0f64;
            let mut rss_anon_kb = 0u64;
            let mut threads = rp.threads;
            let mut proc_count = 1u32;

            if role == ProcRole::Trainer || role == ProcRole::Scorer {
                let is_sub_run = logdir
                    .as_ref()
                    .map(|ld| subscribed_logdirs.contains(ld))
                    .unwrap_or(false);
                if collect_rss || is_sub_run {
                    let dt = self
                        .prev_run_ts
                        .insert(rp.pid, ts)
                        .map(|p| (ts - p).max(0.1))
                        .unwrap_or(2.0);
                    let tree = collect_subtree(rp.pid, &self.children_scratch);
                    proc_count = tree.len() as u32;
                    threads = 0;
                    let want_rss = collect_rss || (sub_rss_due && is_sub_run);
                    for &tpid in &tree {
                        self.tracked_scratch.insert(tpid);
                        if tpid != rp.pid {
                            if let Some(ref ld) = logdir {
                                self.child_worker_pids.insert(tpid, ld.clone());
                            }
                        }
                        if let Some(tp) = self.procs_scratch.get(&tpid) {
                            threads = threads.saturating_add(tp.threads);
                            if let Some(&prev) = self.prev_ticks.get(&tpid) {
                                let d_ticks = tp.cpu_ticks.saturating_sub(prev) as f64;
                                cpu_pct += (d_ticks / self.clk_tck / dt) * 100.0;
                            }
                            if want_rss {
                                rss_anon_kb = rss_anon_kb.saturating_add(read_rss_anon_kb_fast(
                                    tpid,
                                    &mut self.path_scratch,
                                    &mut self.status_raw,
                                ));
                            }
                        }
                    }
                } else {
                    self.tracked_scratch.insert(rp.pid);
                }
            } else {
                self.tracked_scratch.insert(rp.pid);
            }

            // Keep parent chain up to tmux tracked too
            let mut anc = rp.ppid;
            for _ in 0..8 {
                if anc == 0 {
                    break;
                }
                self.tracked_scratch.insert(anc);
                anc = self.procs_scratch.get(&anc).map(|p| p.ppid).unwrap_or(0);
            }

            let tmux_session = find_tmux_session(rp.pid, &self.procs_scratch, &self.proc_cache);

            results.push(LiveProcInfo {
                run_logdir: logdir.take(),
                batch_root,
                run_name: run_name.take(),
                role,
                scoring_stage,
                pid: rp.pid,
                cpu_pct,
                rss_anon_mb: rss_anon_kb as f64 / 1024.0,
                threads,
                proc_count,
                tmux_session,
            });
        }

        // Cache unrelated processes so next 2s scans skip them in O(1)
        for (&pid, rp) in &self.procs_scratch {
            if !self.tracked_scratch.contains(&pid) && !rp.is_tmux {
                self.ignored_pids.insert(pid);
                self.proc_cache.remove(&pid);
            }
        }

        // Update tick snapshot for tracked PIDs (preserve skipped children's previous ticks until next 5s tick!)
        self.prev_ticks.retain(|p, _| self.seen_scratch.contains(p));
        for &pid in &self.tracked_scratch {
            if let Some(rp) = self.procs_scratch.get(&pid) {
                self.prev_ticks.insert(pid, rp.cpu_ticks);
            }
        }

        (results, held_locks)
    }
}

fn classify_argv(
    argv: &[String],
) -> Option<(ProcRole, Option<PathBuf>, Option<PathBuf>, Option<String>, Option<String>)> {
    // 1. Trainer: argv has element equal to "train.py" (or ending "/train.py")
    if argv
        .iter()
        .any(|a| a == "train.py" || a.ends_with("/train.py"))
    {
        let logdir = argv
            .iter()
            .find_map(|a| a.strip_prefix("logdir="))
            .map(PathBuf::from);
        if logdir.is_some() {
            return Some((ProcRole::Trainer, logdir, None, None, None));
        }
    }

    // 2. queue.sh
    if argv
        .iter()
        .any(|a| a == "queue.sh" || a.ends_with("/queue.sh"))
    {
        return Some((ProcRole::QueueShell, None, None, None, None));
    }

    // 3. job.sh <name> <variant> <seed>
    if let Some(pos) = argv
        .iter()
        .position(|a| a == "job.sh" || a.ends_with("/job.sh"))
    {
        let run_name = argv.get(pos + 1).cloned();
        if run_name.is_some() {
            return Some((ProcRole::JobShell, None, None, run_name, None));
        }
    }

    // 4. Scorers
    let scorer_stage = argv.iter().find_map(|a| {
        if a.ends_with("archive_run.py") {
            Some("archive")
        } else if a.ends_with("health.py") {
            Some("health")
        } else if a.ends_with("eval_policy.py") {
            Some("eval")
        } else if a.ends_with("ball_capture.py") {
            Some("capture")
        } else if a.ends_with("ball_recall.py") {
            Some("recall")
        } else if a.ends_with("common_frames.py") {
            Some("common")
        } else {
            None
        }
    });

    if let Some(stage) = scorer_stage {
        let mut logdir: Option<PathBuf> = None;
        let mut run_name: Option<String> = None;
        let mut batch_root: Option<PathBuf> = None;
        for i in 0..argv.len() {
            match argv[i].as_str() {
                "--logdir" => {
                    if let Some(v) = argv.get(i + 1) {
                        let p = PathBuf::from(v);
                        batch_root = p.parent().and_then(|x| x.parent()).map(Path::to_path_buf);
                        run_name = p.file_name().map(|s| s.to_string_lossy().into_owned());
                        logdir = Some(p);
                    }
                }
                "--name" => {
                    if let Some(v) = argv.get(i + 1) {
                        run_name = Some(v.clone());
                    }
                }
                "--out" => {
                    if let Some(v) = argv.get(i + 1) {
                        let p = PathBuf::from(v);
                        if batch_root.is_none() {
                            batch_root = p.parent().and_then(|x| x.parent()).map(Path::to_path_buf);
                        }
                        if run_name.is_none() {
                            run_name = p
                                .file_stem()
                                .map(|s| s.to_string_lossy().into_owned());
                        }
                    }
                }
                _ => {}
            }
        }
        // health.py <logdir>/metrics.jsonl
        if stage == "health" && logdir.is_none() {
            if let Some(arg) = argv.iter().find(|a| a.ends_with("/metrics.jsonl")) {
                if let Some(ld) = Path::new(arg).parent() {
                    logdir = Some(ld.to_path_buf());
                    batch_root = ld.parent().and_then(|x| x.parent()).map(Path::to_path_buf);
                    run_name = ld.file_name().map(|s| s.to_string_lossy().into_owned());
                }
            }
        }
        return Some((
            ProcRole::Scorer,
            logdir,
            batch_root,
            run_name,
            Some(stage.to_string()),
        ));
    }

    None
}

enum TrainerPidCheck {
    Verified,
    Starting,
    Mismatch,
}

fn trainer_pid_check(logdir: &Path, pid: u32) -> TrainerPidCheck {
    let Ok(rd) = fsread::read_dir(logdir) else {
        return TrainerPidCheck::Starting; // logdir not created yet (very early startup)
    };
    let mut found_any_event = false;
    let pid_token = format!(".{pid}.");
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        if name.starts_with("events.out.tfevents.") {
            found_any_event = true;
            if name.contains(&pid_token) {
                return TrainerPidCheck::Verified;
            }
        }
    }
    if found_any_event {
        TrainerPidCheck::Mismatch
    } else {
        TrainerPidCheck::Starting
    }
}

fn scan_job_lock_fds(pid: u32) -> Vec<PathBuf> {
    let mut out = Vec::new();
    // Fast path: job.sh opens locks/<name>.lock on fd 8 (queue.sh on fd 9)
    for fd in [8u32, 9u32] {
        if let Ok(target) = fs::read_link(format!("/proc/{pid}/fd/{fd}")) {
            if target
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.ends_with(".lock"))
                .unwrap_or(false)
            {
                out.push(target);
            }
        }
    }
    out
}

fn collect_subtree(root_pid: u32, children: &HashMap<u32, Vec<u32>>) -> Vec<u32> {
    let mut out = Vec::with_capacity(40);
    let mut stack = vec![root_pid];
    let mut seen = HashSet::new();
    while let Some(pid) = stack.pop() {
        if !seen.insert(pid) {
            continue;
        }
        out.push(pid);
        if let Some(ch) = children.get(&pid) {
            for &c in ch {
                stack.push(c);
            }
        }
    }
    out
}

fn read_cmdline(path: &Path) -> Vec<String> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    bytes
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect()
}

fn parse_proc_stat(stat: &str) -> Option<(&str, u32, u64, u64, u32, u64)> {
    // Format: `<pid> (<comm>) <state> <ppid> ... <utime=14> <stime=15> ... <num_threads=20> <itrealvalue=21> <starttime=22>`
    let lparen = stat.find('(')?;
    let rparen = stat.rfind(')')?;
    let comm = &stat[lparen + 1..rparen];
    let after = stat.get(rparen + 2..)?;
    let mut it = after.split_whitespace();
    let _state = it.next()?;
    let ppid = it.next()?.parse::<u32>().ok()?;
    // skip fields 5..=13 (9 fields)
    for _ in 0..9 {
        it.next()?;
    }
    let utime = it.next()?.parse::<u64>().ok()?;
    let stime = it.next()?.parse::<u64>().ok()?;
    // skip fields 16..=19 (4 fields)
    for _ in 0..4 {
        it.next();
    }
    let threads = it.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(1);
    let _itreal = it.next();
    let starttime = it.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    Some((comm, ppid, utime, stime, threads, starttime))
}

/// Single-read() fast parser for `RssAnon:` in `/proc/<pid>/status` (1 read syscall instead of 2!).
fn read_rss_anon_kb_fast(pid: u32, path_buf: &mut String, buf: &mut [u8; 2048]) -> u64 {
    use std::fmt::Write;
    path_buf.clear();
    let _ = write!(path_buf, "/proc/{pid}/status");
    let Ok(mut f) = File::open(&*path_buf) else {
        return 0;
    };
    let Ok(n) = f.read(buf) else {
        return 0;
    };
    let slice = &buf[..n];
    const NEEDLE: &[u8] = b"\nRssAnon:";
    for i in 0..slice.len().saturating_sub(NEEDLE.len()) {
        if &slice[i..i + NEEDLE.len()] == NEEDLE {
            let mut j = i + NEEDLE.len();
            while j < slice.len() && (slice[j] == b' ' || slice[j] == b'\t') {
                j += 1;
            }
            let mut val: u64 = 0;
            while j < slice.len() && slice[j].is_ascii_digit() {
                val = val * 10 + (slice[j] - b'0') as u64;
                j += 1;
            }
            return val;
        }
    }
    0
}

fn find_tmux_session(
    mut pid: u32,
    procs: &HashMap<u32, RawProc>,
    cache: &HashMap<u32, CachedProcMeta>,
) -> Option<String> {
    for _ in 0..16 {
        let rp = procs.get(&pid)?;
        if rp.is_tmux {
            if let Some(meta) = cache.get(&pid) {
                for i in 0..meta.argv.len() {
                    if (meta.argv[i] == "-s" || meta.argv[i] == "-t") && i + 1 < meta.argv.len() {
                        return Some(meta.argv[i + 1].clone());
                    }
                }
            }
            return Some("tmux".into());
        }
        if rp.ppid == 0 || rp.ppid == pid {
            break;
        }
        pid = rp.ppid;
    }
    None
}
