;;; test-phase3-nogil-workers.el --- Phase 3 A15 No-GIL worker pool acceptance -*- lexical-binding: t; -*-

;;; Commentary:
;; Verifies A15 against the built terminal FEmacs binary:
;;  - Background worker pool runs with 2..=4 live OS worker threads
;;  - Off-thread parallel search, highlight/tokenization, and AOT object compile
;;    execute over immutable Rope snapshots without blocking the main thread
;;  - Valid results apply atomically when buffer revision matches
;;  - Stale results from edited buffers are discarded cleanly without corrupting state.

;;; Code:

(require 'cl-lib)

(defun p3-wk--assert (cond fmt &rest args)
  "Abort non-zero if COND is nil, formatting FMT with ARGS."
  (unless cond
    (princ (concat "FAIL(A15): " (apply #'format fmt args) "\n") #'external-debugging-output)
    (kill-emacs 1)))

(defun p3-wk--wait-jobs (job-ids &optional timeout-s)
  "Poll `femacs-worker-poll' until all JOB-IDS resolve or TIMEOUT-S expires."
  (let ((pending (copy-sequence job-ids))
        (out nil)
        (deadline (+ (float-time) (or timeout-s 10.0))))
    (while (and pending (< (float-time) deadline))
      (dolist (res (femacs-worker-poll))
        (let ((jid (plist-get res :job)))
          (when (memq jid pending)
            (setq pending (delq jid pending))
            (push res out))))
      (when pending
        (sleep-for 0.005)))
    out))

(defun p3-wk--bytecompile-sample-fn ()
  "Return a compiled closure suitable for background AOT worker verification."
  (byte-compile (lambda (x) (+ (* x 3) 7))))

(defun p3-wk--run-a15 ()
  "Execute full A15 No-GIL background worker pool acceptance."
  (let* ((st0 (femacs-worker-status))
         (workers (plist-get st0 :workers)))
    (princ (format "A15 initial worker status: %S\n" st0))
    (p3-wk--assert (and (integerp workers) (>= workers 2) (<= workers 4))
                   "expected 2..=4 workers, got %S" workers))

  (let* ((this-file (expand-file-name load-file-name))
         (repo (directory-file-name (file-name-directory (directory-file-name (file-name-directory this-file)))))
         (aot-dir (expand-file-name "build/phase3-bench" repo))
         (aot-obj (expand-file-name "worker_sample.o" aot-dir))
         (buf (generate-new-buffer " *p3-workers*"))
         (stale-buf (generate-new-buffer " *p3-workers-stale*")))
    (make-directory aot-dir t)
    (when (file-exists-p aot-obj) (delete-file aot-obj))
    (unwind-protect
        (progn
          ;; Populate concurrent target buffer (>= 300 KiB + Lisp syntax tokens)
          (with-current-buffer buf
            (let ((line ";; comment-tok\n(defun sample-work (x) \"str-tok\" (let ((y 42)) (+ x y)))\n"))
              (dotimes (_ 4500)
                (insert line)))
            (insert "(defun WORKER_NEEDLE_SYM (x) x)\n")
            (let* ((rstats (femacs-rope-stats))
                   (rev (plist-get rstats :revision))
                   (aot-fn (p3-wk--bytecompile-sample-fn))
                   (j-search (femacs-worker-submit-search "WORKER_NEEDLE_SYM" buf 64))
                   (j-hi (femacs-worker-submit-highlight buf 1 (min 50000 (point-max))))
                   (j-aot (femacs-worker-submit-aot aot-fn aot-obj))
                   (results (p3-wk--wait-jobs (list j-search j-hi j-aot) 15.0))
                   (r-search (cl-find j-search results :key (lambda (x) (plist-get x :job))))
                   (r-hi (cl-find j-hi results :key (lambda (x) (plist-get x :job))))
                   (r-aot (cl-find j-aot results :key (lambda (x) (plist-get x :job)))))
              (p3-wk--assert r-search "search job did not complete")
              (p3-wk--assert r-hi "highlight job did not complete")
              (p3-wk--assert r-aot "aot job did not complete")
              (let ((matches (plist-get r-search :matches))
                    (spans (plist-get r-hi :spans)))
                (princ (format "A15 parallel search matches=%S worker=%S us=%S\n"
                               matches (plist-get r-search :worker) (plist-get r-search :elapsed-us)))
                (p3-wk--assert (= (length matches) 1)
                               "expected 1 parallel search match, got %S" matches)
                (princ (format "A15 parallel highlight spans=%d worker=%S us=%S\n"
                               (length spans) (plist-get r-hi :worker) (plist-get r-hi :elapsed-us)))
                (p3-wk--assert (> (length spans) 10)
                               "expected > 10 highlight spans, got %d" (length spans))
                (let ((applied (femacs-worker-apply-highlight spans rev buf)))
                  (p3-wk--assert (and (integerp applied) (> applied 0))
                                 "expected applied highlight count > 0, got %S" applied)
                  (p3-wk--assert (eq (get-text-property 3 'face) 'font-lock-comment-face)
                                 "expected comment face at pos 3, got %S"
                                 (get-text-property 3 'face))))
              (princ (format "A15 background AOT: %S\n" r-aot))
              (p3-wk--assert (null (plist-get r-aot :error))
                             "AOT worker error: %S" (plist-get r-aot :error))
              (p3-wk--assert (and (file-regular-p aot-obj) (> (plist-get r-aot :bytes) 0))
                             "missing background AOT object %s" aot-obj)))

          ;; Stale revision discard check under concurrent live mutation
          (with-current-buffer stale-buf
            (let ((line ";; stale-check-comment\n(defun stale-fn (a) \"s\" (+ a 1))\n"))
              (dotimes (_ 1200)
                (insert line)))
            (let* ((stale-rev (plist-get (femacs-rope-stats) :revision))
                   (j-hi (femacs-worker-submit-highlight stale-buf))
                   (_ (p3-wk--assert (integerp j-hi) "invalid highlight job id"))
                   (_ (progn
                        (goto-char (point-min))
                        (insert ";; MUTATED-LIVE-ON-MAIN\n")))
                   (res-list nil)
                   (deadline (+ (float-time) 5.0)))
              ;; Wait until worker finished executing job 4 before polling so stale filtering is exercised.
              (while (and (< (float-time) deadline)
                          (< (plist-get (femacs-worker-status) :completed) 4))
                (sleep-for 0.005))
              (setq res-list (femacs-worker-poll j-hi))
              (when res-list
                ;; Even if completed just before poll, apply-highlight MUST reject stale revision.
                (let* ((first (car res-list))
                       (spans (plist-get first :spans))
                       (applied (femacs-worker-apply-highlight spans stale-rev stale-buf)))
                  (p3-wk--assert (null applied)
                                 "stale highlight must be rejected, got applied=%S" applied)))
              (p3-wk--assert (null (get-text-property 5 'face))
                             "stale highlight corrupted live buffer properties")
              (let ((st1 (femacs-worker-status)))
                (princ (format "A15 final worker status: %S\n" st1))
                (p3-wk--assert (> (plist-get st1 :dropped-stale) 0)
                               "expected :dropped-stale > 0, got %S" st1)
                (p3-wk--assert (> (plist-get st1 :parallel-searches) 0) "expected parallel searches > 0")
                (p3-wk--assert (> (plist-get st1 :parallel-highlights) 0) "expected parallel highlights > 0")
                (p3-wk--assert (> (plist-get st1 :aot-compiled) 0) "expected aot-compiled > 0")))))
      (when (file-exists-p aot-obj) (delete-file aot-obj))
      (when (buffer-live-p stale-buf) (kill-buffer stale-buf))
      (when (buffer-live-p buf) (kill-buffer buf))))

  (princ "A15_ALL_PASS\n"))

(p3-wk--run-a15)
;;; test-phase3-nogil-workers.el ends here
