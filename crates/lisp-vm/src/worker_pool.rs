#![forbid(unsafe_code)]
//! `No-GIL` Multi-Core Editor Worker Pool (`C18`).
//!
//! Operates 100% in safe Rust over immutable `Arc<RopeText>` snapshots, pure-Rust
//! SIMD/syntax scanners, and Cranelift Tier-2 AOT byte snapshots. Zero VM `Lisp_Object`
//! pointers or `unsafe` blocks cross into worker threads. Every result carries
//! `(buffer_id, snapshot_revision)` so results superseded by newer edits are rejected cleanly
//! on poll without blocking the Lisp/UI thread.

use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use crate::rope::RopeText;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum JobPriority {
    BackgroundAot = 1,
    Highlight = 2,
    Search = 3,
}

#[derive(Clone, Debug)]
pub enum WorkerTaskKind {
    Search {
        buffer_id: usize,
        revision: u64,
        rope: Arc<RopeText>,
        needle: Vec<u8>,
        max_hits: usize,
    },
    Highlight {
        buffer_id: usize,
        revision: u64,
        rope: Arc<RopeText>,
        start_byte: usize,
        end_byte: usize,
    },
    AotCompile {
        sym_name: String,
        out_path: PathBuf,
        code: Vec<u8>,
        const_len: usize,
        constants: Vec<u64>,
        nargs: usize,
        max_stack: usize,
        self_sym: Option<u64>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HighlightSpan {
    pub start_byte: usize,
    pub end_byte: usize,
    pub kind: &'static str,
}

#[derive(Clone, Debug)]
pub enum WorkerOutcome {
    Search {
        owner_id: u64,
        job_id: u64,
        buffer_id: usize,
        revision: u64,
        matches: Vec<usize>,
        elapsed_us: u64,
        worker_id: usize,
    },
    Highlight {
        owner_id: u64,
        job_id: u64,
        buffer_id: usize,
        revision: u64,
        spans: Vec<HighlightSpan>,
        elapsed_us: u64,
        worker_id: usize,
    },
    AotCompiled {
        owner_id: u64,
        job_id: u64,
        sym_name: String,
        out_path: PathBuf,
        bytes_written: usize,
        compile_ns: u64,
        elapsed_us: u64,
        worker_id: usize,
        error: Option<String>,
    },
}

impl WorkerOutcome {
    pub fn owner_id(&self) -> u64 {
        match self {
            WorkerOutcome::Search { owner_id, .. }
            | WorkerOutcome::Highlight { owner_id, .. }
            | WorkerOutcome::AotCompiled { owner_id, .. } => *owner_id,
        }
    }

    pub fn job_id(&self) -> u64 {
        match self {
            WorkerOutcome::Search { job_id, .. }
            | WorkerOutcome::Highlight { job_id, .. }
            | WorkerOutcome::AotCompiled { job_id, .. } => *job_id,
        }
    }

    pub fn buffer_revision_tag(&self) -> Option<(usize, u64)> {
        match self {
            WorkerOutcome::Search {
                buffer_id,
                revision,
                ..
            }
            | WorkerOutcome::Highlight {
                buffer_id,
                revision,
                ..
            } => Some((*buffer_id, *revision)),
            WorkerOutcome::AotCompiled { .. } => None,
        }
    }
}

struct QueuedJob {
    priority: JobPriority,
    seq: u64,
    owner_id: u64,
    job_id: u64,
    task: WorkerTaskKind,
}

impl PartialEq for QueuedJob {
    fn eq(&self, other: &Self) -> bool {
        self.priority == other.priority && self.seq == other.seq
    }
}

impl Eq for QueuedJob {}

impl PartialOrd for QueuedJob {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for QueuedJob {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.priority
            .cmp(&other.priority)
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

struct QueueState {
    jobs: BinaryHeap<QueuedJob>,
    latest_revisions: HashMap<(u64, usize), u64>,
    completed: VecDeque<WorkerOutcome>,
    in_flight_by_owner: HashMap<u64, usize>,
    dropped_owners: HashSet<u64>,
    shutdown: bool,
}

#[derive(Clone, Debug, Default)]
pub struct WorkerPoolSnapshot {
    pub workers: usize,
    pub queued: usize,
    pub completed_pending: usize,
    pub submitted: u64,
    pub completed: u64,
    pub dropped_stale: u64,
    pub parallel_searches: u64,
    pub parallel_highlights: u64,
    pub aot_compiled: u64,
}

/// Multi-core safe Rust worker pool serving `No-GIL` background tasks for all editor isolates.
pub struct EditorWorkerPool {
    queue: Arc<(Mutex<QueueState>, Condvar)>,
    worker_count: usize,
    next_id: AtomicU64,
    next_seq: AtomicU64,
    submitted: AtomicU64,
    completed: AtomicU64,
    dropped_stale: AtomicU64,
    parallel_searches: AtomicU64,
    parallel_highlights: AtomicU64,
    aot_compiled: AtomicU64,
    shutdown_flag: AtomicBool,
    _handles: Mutex<Vec<JoinHandle<()>>>,
}

impl EditorWorkerPool {
    /// Start a worker pool of `2..=4` OS threads (`available_parallelism` bounded to `[2, 4]`).
    pub fn start(requested_threads: Option<usize>) -> Arc<Self> {
        let auto = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let worker_count = requested_threads.unwrap_or(auto).clamp(2, 4);
        let queue = Arc::new((
            Mutex::new(QueueState {
                jobs: BinaryHeap::new(),
                latest_revisions: HashMap::new(),
                completed: VecDeque::new(),
                in_flight_by_owner: HashMap::new(),
                dropped_owners: HashSet::new(),
                shutdown: false,
            }),
            Condvar::new(),
        ));

        let pool = Arc::new(Self {
            queue: Arc::clone(&queue),
            worker_count,
            next_id: AtomicU64::new(1),
            next_seq: AtomicU64::new(1),
            submitted: AtomicU64::new(0),
            completed: AtomicU64::new(0),
            dropped_stale: AtomicU64::new(0),
            parallel_searches: AtomicU64::new(0),
            parallel_highlights: AtomicU64::new(0),
            aot_compiled: AtomicU64::new(0),
            shutdown_flag: AtomicBool::new(false),
            _handles: Mutex::new(Vec::with_capacity(worker_count)),
        });

        let mut handles = pool._handles.lock().expect("worker handles lock");
        for worker_id in 0..worker_count {
            let pool_ref = Arc::clone(&pool);
            let h = thread::Builder::new()
                .name(format!("femacs-worker-{worker_id}"))
                .spawn(move || worker_loop(worker_id, pool_ref))
                .expect("spawn femacs worker thread");
            handles.push(h);
        }
        drop(handles);
        pool
    }

    /// Notify pool of the newest revision for `(owner_id, buffer_id)` so in-flight stale tasks drop early.
    pub fn publish_revision_for_owner(&self, owner_id: u64, buffer_id: usize, revision: u64) {
        let (lock, _) = &*self.queue;
        let mut st = lock.lock().expect("worker queue lock");
        let entry = st.latest_revisions.entry((owner_id, buffer_id)).or_insert(0);
        if revision > *entry {
            *entry = revision;
        }
    }

    /// Notify pool of the newest revision for `buffer_id` (default owner `0`).
    pub fn publish_revision(&self, buffer_id: usize, revision: u64) {
        self.publish_revision_for_owner(0, buffer_id, revision);
    }

    /// Submit a non-blocking task scoped to `owner_id` and return its monotonic `job_id`.
    pub fn submit_for_owner(&self, owner_id: u64, priority: JobPriority, task: WorkerTaskKind) -> u64 {
        let job_id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        let (lock, cv) = &*self.queue;
        {
            let mut st = lock.lock().expect("worker queue lock");
            st.dropped_owners.remove(&owner_id);
            match &task {
                WorkerTaskKind::Search {
                    buffer_id,
                    revision,
                    ..
                }
                | WorkerTaskKind::Highlight {
                    buffer_id,
                    revision,
                    ..
                } => {
                    let cur = st
                        .latest_revisions
                        .entry((owner_id, *buffer_id))
                        .or_insert(*revision);
                    if *revision > *cur {
                        *cur = *revision;
                    }
                }
                WorkerTaskKind::AotCompile { .. } => {}
            }
            st.jobs.push(QueuedJob {
                priority,
                seq,
                owner_id,
                job_id,
                task,
            });
            self.submitted.fetch_add(1, Ordering::Relaxed);
        }
        cv.notify_one();
        job_id
    }

    /// Submit a non-blocking task (default owner `0`) and return its monotonic `job_id`.
    pub fn submit(&self, priority: JobPriority, task: WorkerTaskKind) -> u64 {
        self.submit_for_owner(0, priority, task)
    }

    pub fn submit_search_for_owner(
        &self,
        owner_id: u64,
        buffer_id: usize,
        revision: u64,
        rope: Arc<RopeText>,
        needle: Vec<u8>,
        max_hits: usize,
    ) -> u64 {
        self.submit_for_owner(
            owner_id,
            JobPriority::Search,
            WorkerTaskKind::Search {
                buffer_id,
                revision,
                rope,
                needle,
                max_hits,
            },
        )
    }

    pub fn submit_search(
        &self,
        buffer_id: usize,
        revision: u64,
        rope: Arc<RopeText>,
        needle: Vec<u8>,
        max_hits: usize,
    ) -> u64 {
        self.submit_search_for_owner(0, buffer_id, revision, rope, needle, max_hits)
    }

    pub fn submit_highlight_for_owner(
        &self,
        owner_id: u64,
        buffer_id: usize,
        revision: u64,
        rope: Arc<RopeText>,
        start_byte: usize,
        end_byte: usize,
    ) -> u64 {
        self.submit_for_owner(
            owner_id,
            JobPriority::Highlight,
            WorkerTaskKind::Highlight {
                buffer_id,
                revision,
                rope,
                start_byte,
                end_byte,
            },
        )
    }

    pub fn submit_highlight(
        &self,
        buffer_id: usize,
        revision: u64,
        rope: Arc<RopeText>,
        start_byte: usize,
        end_byte: usize,
    ) -> u64 {
        self.submit_highlight_for_owner(0, buffer_id, revision, rope, start_byte, end_byte)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn submit_aot_for_owner(
        &self,
        owner_id: u64,
        sym_name: String,
        out_path: PathBuf,
        code: Vec<u8>,
        const_len: usize,
        constants: Vec<u64>,
        nargs: usize,
        max_stack: usize,
        self_sym: Option<u64>,
    ) -> u64 {
        self.submit_for_owner(
            owner_id,
            JobPriority::BackgroundAot,
            WorkerTaskKind::AotCompile {
                sym_name,
                out_path,
                code,
                const_len,
                constants,
                nargs,
                max_stack,
                self_sym,
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn submit_aot(
        &self,
        sym_name: String,
        out_path: PathBuf,
        code: Vec<u8>,
        const_len: usize,
        constants: Vec<u64>,
        nargs: usize,
        max_stack: usize,
        self_sym: Option<u64>,
    ) -> u64 {
        self.submit_aot_for_owner(
            0,
            sym_name,
            out_path,
            code,
            const_len,
            constants,
            nargs,
            max_stack,
            self_sym,
        )
    }

    /// Record external stale-result rejection (e.g., UI/Lisp thread checks latest buffer revision).
    pub fn note_stale_dropped(&self, count: u64) {
        self.dropped_stale.fetch_add(count, Ordering::Relaxed);
    }

    /// Purge queued/completed jobs and mark any in-flight tasks for a torn-down `owner_id`.
    pub fn purge_owner(&self, owner_id: u64) {
        if owner_id == 0 {
            return;
        }
        let (lock, _) = &*self.queue;
        let mut st = lock.lock().expect("worker queue lock");
        let kept: Vec<_> = st.jobs.drain().filter(|j| j.owner_id != owner_id).collect();
        st.jobs = BinaryHeap::from(kept);
        st.completed.retain(|o| o.owner_id() != owner_id);
        st.latest_revisions.retain(|&(oid, _), _| oid != owner_id);
        if st.in_flight_by_owner.get(&owner_id).copied().unwrap_or(0) > 0 {
            st.dropped_owners.insert(owner_id);
        }
    }

    /// Drain completed results owned by `owner_id`, keeping other owners' entries untouched.
    pub fn poll_filtered_for_owner<F>(
        &self,
        owner_id: u64,
        target_job: Option<u64>,
        mut is_fresh: F,
    ) -> Vec<WorkerOutcome>
    where
        F: FnMut(usize, u64) -> bool,
    {
        let (lock, _) = &*self.queue;
        let mut st = lock.lock().expect("worker queue lock");
        let mut kept = Vec::new();
        let mut remainder = VecDeque::with_capacity(st.completed.len());

        while let Some(item) = st.completed.pop_front() {
            if item.owner_id() != owner_id {
                remainder.push_back(item);
                continue;
            }
            if let Some(id) = target_job {
                if item.job_id() != id {
                    remainder.push_back(item);
                    continue;
                }
            }
            if let Some((buf_id, rev)) = item.buffer_revision_tag() {
                if !is_fresh(buf_id, rev) {
                    self.dropped_stale.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
            }
            kept.push(item);
        }
        st.completed = remainder;
        kept
    }

    /// Drain completed results (default owner `0`), filtering against `is_fresh(buffer_id, revision)`.
    pub fn poll_filtered<F>(&self, target_job: Option<u64>, is_fresh: F) -> Vec<WorkerOutcome>
    where
        F: FnMut(usize, u64) -> bool,
    {
        self.poll_filtered_for_owner(0, target_job, is_fresh)
    }

    /// Snapshot metrics without blocking workers.
    pub fn snapshot(&self) -> WorkerPoolSnapshot {
        let (lock, _) = &*self.queue;
        let st = lock.lock().expect("worker queue lock");
        WorkerPoolSnapshot {
            workers: self.worker_count,
            queued: st.jobs.len(),
            completed_pending: st.completed.len(),
            submitted: self.submitted.load(Ordering::Relaxed),
            completed: self.completed.load(Ordering::Relaxed),
            dropped_stale: self.dropped_stale.load(Ordering::Relaxed),
            parallel_searches: self.parallel_searches.load(Ordering::Relaxed),
            parallel_highlights: self.parallel_highlights.load(Ordering::Relaxed),
            aot_compiled: self.aot_compiled.load(Ordering::Relaxed),
        }
    }

    pub fn worker_count(&self) -> usize {
        self.worker_count
    }
}

impl Drop for EditorWorkerPool {
    fn drop(&mut self) {
        self.shutdown_flag.store(true, Ordering::Release);
        let (lock, cv) = &*self.queue;
        {
            let mut st = lock.lock().expect("worker queue lock");
            st.shutdown = true;
        }
        cv.notify_all();
    }
}

static GLOBAL_POOL: OnceLock<Arc<EditorWorkerPool>> = OnceLock::new();

/// Access the process-wide `No-GIL` multi-core editor worker pool (`2..=4` threads).
pub fn global_worker_pool() -> &'static Arc<EditorWorkerPool> {
    GLOBAL_POOL.get_or_init(|| EditorWorkerPool::start(None))
}

/// Purge pending/completed results for `owner_id` only if the global worker pool was already started.
pub(crate) fn purge_owner_outcomes_if_initialized(owner_id: u64) {
    if owner_id == 0 {
        return;
    }
    if let Some(pool) = GLOBAL_POOL.get() {
        pool.purge_owner(owner_id);
    }
}

fn worker_loop(worker_id: usize, pool: Arc<EditorWorkerPool>) {
    let (lock, cv) = &*pool.queue;
    loop {
        let job = {
            let mut st = lock.lock().expect("worker queue lock");
            loop {
                if st.shutdown || pool.shutdown_flag.load(Ordering::Acquire) {
                    return;
                }
                if let Some(j) = st.jobs.pop() {
                    if st.dropped_owners.contains(&j.owner_id) {
                        continue;
                    }
                    // Reject stale queued tasks immediately before executing work.
                    let is_stale = match &j.task {
                        WorkerTaskKind::Search {
                            buffer_id,
                            revision,
                            ..
                        }
                        | WorkerTaskKind::Highlight {
                            buffer_id,
                            revision,
                            ..
                        } => st
                            .latest_revisions
                            .get(&(j.owner_id, *buffer_id))
                            .is_some_and(|&latest| *revision < latest),
                        WorkerTaskKind::AotCompile { .. } => false,
                    };
                    if is_stale {
                        pool.dropped_stale.fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                    *st.in_flight_by_owner.entry(j.owner_id).or_insert(0) += 1;
                    break j;
                }
                st = cv.wait(st).expect("worker condvar wait");
            }
        };

        let owner_id = job.owner_id;
        let t0 = Instant::now();
        let outcome: Option<WorkerOutcome> = match job.task {
            WorkerTaskKind::Search {
                buffer_id,
                revision,
                rope,
                needle,
                max_hits,
            } => {
                let mut matches = Vec::new();
                let mut aborted = false;
                if !needle.is_empty() && max_hits > 0 {
                    let mut pos = 0usize;
                    let total = rope.byte_len();
                    while matches.len() < max_hits && pos + needle.len() <= total {
                        // Bail out cooperatively if a newer edit revision or owner teardown superseded us.
                        if (matches.len() & 31) == 0 {
                            let st = lock.lock().expect("worker queue lock");
                            if st.dropped_owners.contains(&owner_id) {
                                aborted = true;
                                break;
                            }
                            if st
                                .latest_revisions
                                .get(&(owner_id, buffer_id))
                                .is_some_and(|&latest| revision < latest)
                            {
                                pool.dropped_stale.fetch_add(1, Ordering::Relaxed);
                                aborted = true;
                                break;
                            }
                        }
                        if let Some(hit) = rope.find_bytes_forward(pos, total, &needle) {
                            matches.push(hit);
                            pos = hit + needle.len().max(1);
                        } else {
                            break;
                        }
                    }
                }
                if aborted {
                    None
                } else {
                    pool.parallel_searches.fetch_add(1, Ordering::Relaxed);
                    Some(WorkerOutcome::Search {
                        owner_id,
                        job_id: job.job_id,
                        buffer_id,
                        revision,
                        matches,
                        elapsed_us: t0.elapsed().as_micros() as u64,
                        worker_id,
                    })
                }
            }
            WorkerTaskKind::Highlight {
                buffer_id,
                revision,
                rope,
                start_byte,
                end_byte,
            } => {
                let spans = compute_highlight_spans(&rope, start_byte, end_byte);
                pool.parallel_highlights.fetch_add(1, Ordering::Relaxed);
                Some(WorkerOutcome::Highlight {
                    owner_id,
                    job_id: job.job_id,
                    buffer_id,
                    revision,
                    spans,
                    elapsed_us: t0.elapsed().as_micros() as u64,
                    worker_id,
                })
            }
            WorkerTaskKind::AotCompile {
                sym_name,
                out_path,
                code,
                const_len,
                constants,
                nargs,
                max_stack,
                self_sym,
            } => {
                #[cfg(feature = "cranelift_jit")]
                let res = crate::jit::compiler::compile_bytecode_to_object(
                    &sym_name,
                    &code,
                    const_len,
                    &constants,
                    nargs,
                    max_stack,
                    self_sym,
                )
                .and_then(|bytes| {
                    if let Some(parent) = out_path.parent() {
                        if !parent.as_os_str().is_empty() {
                            std::fs::create_dir_all(parent)
                                .map_err(|e| format!("create dir failed: {e}"))?;
                        }
                    }
                    std::fs::write(&out_path, &bytes)
                        .map_err(|e| format!("write .o failed: {e}"))?;
                    Ok(bytes.len())
                });
                #[cfg(not(feature = "cranelift_jit"))]
                let res: Result<usize, String> = {
                    let _ = (
                        &sym_name,
                        &code,
                        const_len,
                        &constants,
                        nargs,
                        max_stack,
                        self_sym,
                    );
                    Err("cranelift_jit disabled".into())
                };
                let compile_ns = t0.elapsed().as_nanos() as u64;
                let (bytes_written, error) = match res {
                    Ok(n) => {
                        pool.aot_compiled.fetch_add(1, Ordering::Relaxed);
                        (n, None)
                    }
                    Err(e) => (0, Some(e)),
                };
                Some(WorkerOutcome::AotCompiled {
                    owner_id,
                    job_id: job.job_id,
                    sym_name,
                    out_path,
                    bytes_written,
                    compile_ns,
                    elapsed_us: compile_ns / 1000,
                    worker_id,
                    error,
                })
            }
        };

        let mut st = lock.lock().expect("worker queue lock");
        let remaining_in_flight = if let Some(cnt) = st.in_flight_by_owner.get_mut(&owner_id) {
            *cnt = cnt.saturating_sub(1);
            let rem = *cnt;
            if rem == 0 {
                st.in_flight_by_owner.remove(&owner_id);
            }
            rem
        } else {
            0
        };
        let owner_dropped = st.dropped_owners.contains(&owner_id);
        if owner_dropped && remaining_in_flight == 0 {
            st.dropped_owners.remove(&owner_id);
        }
        if let Some(outcome) = outcome {
            if !owner_dropped {
                let stale_done = outcome
                    .buffer_revision_tag()
                    .is_some_and(|(buf_id, rev)| {
                        st.latest_revisions
                            .get(&(owner_id, buf_id))
                            .is_some_and(|&latest| rev < latest)
                    });
                if stale_done {
                    pool.dropped_stale.fetch_add(1, Ordering::Relaxed);
                } else {
                    pool.completed.fetch_add(1, Ordering::Relaxed);
                    st.completed.push_back(outcome);
                }
            }
        }
    }
}

/// Fast lexical/syntax highlight span scanner over an immutable `RopeText` snapshot.
pub fn compute_highlight_spans(
    rope: &RopeText,
    start_byte: usize,
    end_byte: usize,
) -> Vec<HighlightSpan> {
    let total = rope.byte_len();
    let end = end_byte.min(total);
    if start_byte >= end {
        return Vec::new();
    }
    let mut text = vec![0u8; end - start_byte];
    rope.copy_byte_range(start_byte, end, &mut text);

    let mut spans = Vec::new();
    let mut i = 0usize;
    while i < text.len() {
        let b = text[i];
        if b == b';' {
            let s = i;
            while i < text.len() && text[i] != b'\n' {
                i += 1;
            }
            spans.push(HighlightSpan {
                start_byte: start_byte + s,
                end_byte: start_byte + i,
                kind: "comment",
            });
            continue;
        }
        if b == b'"' {
            let s = i;
            i += 1;
            while i < text.len() {
                if text[i] == b'\\' && i + 1 < text.len() {
                    i += 2;
                    continue;
                }
                if text[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            spans.push(HighlightSpan {
                start_byte: start_byte + s,
                end_byte: start_byte + i,
                kind: "string",
            });
            continue;
        }
        if b == b':' && i + 1 < text.len() && is_ident_byte(text[i + 1]) {
            let s = i;
            i += 1;
            while i < text.len() && is_ident_byte(text[i]) {
                i += 1;
            }
            spans.push(HighlightSpan {
                start_byte: start_byte + s,
                end_byte: start_byte + i,
                kind: "constant",
            });
            continue;
        }
        if is_ident_byte(b) {
            let s = i;
            while i < text.len() && is_ident_byte(text[i]) {
                i += 1;
            }
            let word = &text[s..i];
            if matches!(
                word,
                b"defun" | b"defvar" | b"defmacro" | b"let" | b"let*" | b"if" | b"when" | b"unless"
                    | b"cond" | b"while" | b"lambda" | b"fn" | b"struct" | b"enum" | b"impl"
                    | b"pub" | b"return"
            ) {
                spans.push(HighlightSpan {
                    start_byte: start_byte + s,
                    end_byte: start_byte + i,
                    kind: "keyword",
                });
            }
            continue;
        }
        i += 1;
    }
    spans
}

#[inline]
fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'*' | b'+' | b'/' | b'?' | b'!')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait_job(
        pool: &EditorWorkerPool,
        job_id: u64,
        latest_rev: u64,
    ) -> Vec<WorkerOutcome> {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            let out = pool.poll_filtered(Some(job_id), |_, rev| rev == latest_rev);
            if !out.is_empty() {
                return out;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Vec::new()
    }

    #[test]
    fn worker_pool_executes_search_aot_and_drops_stale_revisions() {
        let pool = EditorWorkerPool::start(Some(2));
        let rope = Arc::new(RopeText::from_bytes(b"hello world needle tail", true));
        pool.publish_revision(1, 1);

        let search_job = pool.submit_search(1, 1, Arc::clone(&rope), b"needle".to_vec(), 8);
        let hits = wait_job(&pool, search_job, 1);
        assert_eq!(hits.len(), 1);
        match &hits[0] {
            WorkerOutcome::Search { matches, .. } => assert_eq!(matches, &[12]),
            other => panic!("unexpected search outcome: {other:?}"),
        }

        let stale_hl = pool.submit_highlight(1, 1, Arc::clone(&rope), 0, 23);
        pool.publish_revision(1, 2);
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            let drained = pool.poll_filtered(Some(stale_hl), |_, rev| rev >= 2);
            assert!(drained.is_empty());
            if pool.snapshot().dropped_stale >= 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(pool.snapshot().dropped_stale >= 1);

        let obj_path = std::env::temp_dir().join(format!(
            "femacs-worker-aot-test-{}.o",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&obj_path);
        let aot_job = pool.submit_aot(
            "femacs_worker_aot_fn".to_string(),
            obj_path.clone(),
            vec![0o300, 0o124, 0o207],
            1,
            vec![0x04],
            0,
            4,
            None,
        );
        let aot_out = wait_job(&pool, aot_job, 2);
        assert_eq!(aot_out.len(), 1);
        match &aot_out[0] {
            WorkerOutcome::AotCompiled {
                bytes_written,
                error,
                ..
            } => {
                assert!(error.is_none(), "AOT worker error: {error:?}");
                assert!(*bytes_written > 64);
            }
            other => panic!("unexpected AOT outcome: {other:?}"),
        }
        let _ = std::fs::remove_file(&obj_path);
    }

    #[test]
    fn worker_pool_isolates_aot_and_search_outcomes_by_owner() {
        let pool = EditorWorkerPool::start(Some(2));
        let rope = Arc::new(RopeText::from_bytes(b"isolate owner needle scan", true));
        let obj_path = std::env::temp_dir().join(format!(
            "femacs-worker-owner-aot-{}.o",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&obj_path);

        let aot_job = pool.submit_aot_for_owner(
            101,
            "owner_101_fn".to_string(),
            obj_path.clone(),
            vec![0o300, 0o124, 0o207],
            1,
            vec![0x04],
            0,
            4,
            None,
        );
        let search_job =
            pool.submit_search_for_owner(101, 1, 1, Arc::clone(&rope), b"needle".to_vec(), 8);

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if pool.snapshot().completed >= 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }

        // Foreign owner polling with None or explicit job_id cannot steal or drop owner 101 results.
        assert!(
            pool.poll_filtered_for_owner(202, None, |_, _| true)
                .is_empty()
        );
        assert!(
            pool.poll_filtered_for_owner(202, Some(aot_job), |_, _| true)
                .is_empty()
        );
        assert!(
            pool.poll_filtered_for_owner(202, Some(search_job), |_, _| true)
                .is_empty()
        );

        let mut owner_outcomes = Vec::new();
        let drain_deadline = Instant::now() + Duration::from_secs(5);
        while owner_outcomes.len() < 2 && Instant::now() < drain_deadline {
            owner_outcomes.extend(pool.poll_filtered_for_owner(101, None, |_, _| true));
            if owner_outcomes.len() < 2 {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        assert_eq!(owner_outcomes.len(), 2);
        let aot_res = owner_outcomes
            .iter()
            .find(|o| o.job_id() == aot_job)
            .expect("owner 101 must keep AOT outcome");
        assert_eq!(aot_res.owner_id(), 101);
        match aot_res {
            WorkerOutcome::AotCompiled {
                bytes_written,
                error,
                ..
            } => {
                #[cfg(feature = "cranelift_jit")]
                {
                    assert!(error.is_none(), "AOT worker error: {error:?}");
                    assert!(*bytes_written > 64);
                }
                #[cfg(not(feature = "cranelift_jit"))]
                {
                    assert!(error.is_some());
                    assert_eq!(*bytes_written, 0);
                }
            }
            other => panic!("unexpected outcome for aot_job: {other:?}"),
        }

        // Purge removes dropped owner's queued/completed work without disturbing another owner.
        let s303 = pool.submit_search_for_owner(303, 1, 1, Arc::clone(&rope), b"owner".to_vec(), 4);
        let s404 = pool.submit_search_for_owner(404, 1, 1, Arc::clone(&rope), b"scan".to_vec(), 4);
        let wait_purge = Instant::now() + Duration::from_secs(5);
        while Instant::now() < wait_purge {
            if pool.snapshot().completed >= 4 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        pool.purge_owner(303);
        assert!(
            pool.poll_filtered_for_owner(303, None, |_, _| true)
                .is_empty()
        );
        assert!(
            pool.poll_filtered_for_owner(303, Some(s303), |_, _| true)
                .is_empty()
        );
        let res404 = pool.poll_filtered_for_owner(404, None, |_, _| true);
        assert_eq!(res404.len(), 1);
        assert_eq!(res404[0].job_id(), s404);
        assert_eq!(res404[0].owner_id(), 404);
        let _ = std::fs::remove_file(&obj_path);
    }
}
