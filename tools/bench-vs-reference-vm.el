;;; bench-vs-reference-vm.el --- Unified multi-engine VM/GC/JIT superiority gate -*- lexical-binding: t; -*-

;;; Commentary:
;; Compares editor binary (`femacs`), standalone No-GIL CLI (`elisp`), and host
;; reference binary across interpreted, 0-GC, bytecode (JIT=1 and JIT=0),
;; GC telemetry, and 4-core No-GIL parallel scaling workloads.
;; Strictly uses core Elisp only so either `femacs` or `elisp` can execute it.

;;; Code:

(require 'cl-lib)
(require 'json)

(defun p4-bvr--die (fmt &rest args)
  (princ (concat "FAIL(A13/A14): " (apply #'format fmt args) "\n") #'external-debugging-output)
  (kill-emacs 1))

(defun p4-bvr--median (nums)
  (let* ((sorted (sort (copy-sequence nums) #'<))
         (n (length sorted)))
    (if (= n 0) 0.0 (float (nth (/ n 2) sorted)))))

(defun p4-bvr--clean-env (overrides)
  (let ((drop-prefixes '("EMACSLOADPATH=" "EMACSDATA=" "EMACSDOC=" "EMACSPATH="
                         "FEMACS_JIT" "LISP_CACHE_DIR=" "LISP_NO_AUTO_WARM="
                         "LISP_CONCURRENCY=" "LC_ALL=")))
    (append
     overrides
     (cl-remove-if
      (lambda (entry)
        (cl-some (lambda (p) (string-prefix-p p entry)) drop-prefixes))
      process-environment))))

(defun p4-bvr--parse-stdout-metrics (txt)
  "Extract BENCH_MS, BENCH_RESULT, GC_STAT, and JIT_STAT from STDOUT."
  (let ((bench-ms nil)
        (res nil)
        (gc-pl nil)
        (jit-pl nil))
    (when (string-match "BENCH_MS=\\([0-9.]+\\)" txt)
      (setq bench-ms (string-to-number (match-string 1 txt))))
    (when (string-match "BENCH_RESULT=\\([^\n]+\\)" txt)
      (setq res (read (match-string 1 txt))))
    (when (string-match "GC_STAT=\\(([^\n]+)\\)" txt)
      (setq gc-pl (read (match-string 1 txt))))
    (when (string-match "JIT_STAT=\\(([^\n]+)\\)" txt)
      (setq jit-pl (read (match-string 1 txt))))
    (list :bench-ms bench-ms :result res :gc gc-pl :jit jit-pl)))

(defun p4-bvr--run (binary env-ov args)
  "Invoke BINARY with ENV-OV and ARGS.  Return plist (:rc :wall-ms :stdout :bench-ms :result :gc :jit)."
  (with-temp-buffer
    (let* ((process-environment (p4-bvr--clean-env env-ov))
           (t0 (float-time))
           (rc (apply #'call-process binary nil (current-buffer) nil args))
           (wall-ms (* (- (float-time) t0) 1000.0))
           (txt (buffer-string))
           (parsed (p4-bvr--parse-stdout-metrics txt)))
      (list :rc rc
            :wall-ms wall-ms
            :stdout txt
            :bench-ms (plist-get parsed :bench-ms)
            :result (plist-get parsed :result)
            :gc (plist-get parsed :gc)
            :jit (plist-get parsed :jit)))))

(defun p4-bvr--run-supervised (elisp-bin binary env-ov args)
  "Invoke BINARY via `ELISP-BIN exec supervise --direct-wait' to collect wait4 CPU and wall timing."
  (with-temp-buffer
    (let* ((process-environment (p4-bvr--clean-env env-ov))
           (sup-args (append (list "exec" "supervise" "--direct-wait" "--timeout-ms" "0" "--" binary) args))
           (rc (apply #'call-process elisp-bin nil (current-buffer) nil sup-args))
           (raw (buffer-string)))
      (unless (eql rc 0)
        (p4-bvr--die "supervisor failed (rc=%S) invoking %s\noutput:\n%s" rc binary raw))
      (let* ((rec (json-read-from-string raw))
             (child-rc (cdr (assq 'exit_code rec)))
             (elapsed-us (cdr (assq 'elapsed_us rec)))
             (cpu-us (cdr (assq 'cpu_us rec)))
             (txt (or (cdr (assq 'stdout rec)) ""))
             (parsed (p4-bvr--parse-stdout-metrics txt)))
        (unless (and (integerp child-rc) (numberp elapsed-us) (numberp cpu-us))
          (p4-bvr--die "missing exit_code/elapsed_us/cpu_us from supervisor receipt:\n%s" raw))
        (list :rc child-rc
              :wall-ms (/ (float elapsed-us) 1000.0)
              :cpu-ms (/ (float cpu-us) 1000.0)
              :stdout txt
              :bench-ms (plist-get parsed :bench-ms)
              :result (plist-get parsed :result)
              :gc (plist-get parsed :gc)
              :jit (plist-get parsed :jit))))))

(defun p4-bvr--eval-expr (binary env-ov expr)
  (let ((r (p4-bvr--run binary env-ov (list "--batch" "-Q" "--eval" expr))))
    (unless (eql (plist-get r :rc) 0)
      (p4-bvr--die "%s failed (rc=%S) on %s\noutput:\n%s"
                   binary (plist-get r :rc) expr (plist-get r :stdout)))
    r))

(defun p4-bvr--measure-inner (binary env-ov expr trials)
  (let (times last-res last-gc last-jit)
    (dotimes (_ trials)
      (let ((r (p4-bvr--eval-expr binary env-ov expr)))
        (unless (plist-get r :bench-ms)
          (p4-bvr--die "missing BENCH_MS from %s\noutput:\n%s" binary (plist-get r :stdout)))
        (push (plist-get r :bench-ms) times)
        (setq last-res (plist-get r :result))
        (setq last-gc (plist-get r :gc))
        (setq last-jit (plist-get r :jit))))
    (list :ms (p4-bvr--median times)
          :result last-res
          :gc last-gc
          :jit last-jit)))

(defun p4-bvr--measure-eval-delta (elisp-bin binary env-ov base-n target-n trials)
  (let ((mk (lambda (n)
              (format "(progn (setq lexical-binding t) (let ((f (lambda (x) (+ x 1))) (i 0) (s 0)) (while (< i %d) (setq s (funcall f i) i (1+ i))) (princ (format \"BENCH_RESULT=%%S\\n\" s))))" n)))
        (cpu-deltas nil)
        (wall-deltas nil)
        (last-res nil))
    (dotimes (_ trials)
      (let* ((r1 (p4-bvr--run-supervised elisp-bin binary env-ov (list "--batch" "-Q" "--eval" (funcall mk base-n))))
             (r2 (p4-bvr--run-supervised elisp-bin binary env-ov (list "--batch" "-Q" "--eval" (funcall mk target-n)))))
        (unless (and (eql (plist-get r1 :rc) 0) (eql (plist-get r2 :rc) 0))
          (p4-bvr--die "%s delta eval failed (rc1=%S rc2=%S)" binary (plist-get r1 :rc) (plist-get r2 :rc)))
        (push (- (plist-get r2 :cpu-ms) (plist-get r1 :cpu-ms)) cpu-deltas)
        (push (- (plist-get r2 :wall-ms) (plist-get r1 :wall-ms)) wall-deltas)
        (setq last-res (plist-get r2 :result))))
    (let ((med-cpu (p4-bvr--median cpu-deltas))
          (med-wall (p4-bvr--median wall-deltas)))
      (when (<= med-cpu 0.0)
        (p4-bvr--die "%s measured non-positive median delta CPU %.3fms (deltas=%S)" binary med-cpu cpu-deltas))
      (list :ms med-cpu :wall-ms med-wall :result last-res))))

(defun p4-bvr--mk-eval-lex-0gc (n)
  (format "(progn (setq lexical-binding t gc-cons-threshold most-positive-fixnum) (let ((f (lambda (x) (+ x 1))) (i 0) (s 0) (t0 (float-time))) (while (< i %d) (setq s (funcall f i) i (1+ i))) (princ (format \"BENCH_MS=%%.3f\\nBENCH_RESULT=%%S\\n\" (* (- (float-time) t0) 1000.0) s))))" n))

(defun p4-bvr--mk-eval-defun-0gc (n)
  (format "(progn (setq lexical-binding t gc-cons-threshold most-positive-fixnum) (defun bvr--d (x) (+ x 1)) (let ((i 0) (s 0) (t0 (float-time))) (while (< i %d) (setq s (bvr--d i) i (1+ i))) (princ (format \"BENCH_MS=%%.3f\\nBENCH_RESULT=%%S\\n\" (* (- (float-time) t0) 1000.0) s))))" n))

(defun p4-bvr--mk-eval-dyn (n zero-gc)
  (format "(progn (setq lexical-binding nil%s) (let ((f (lambda (x) (+ x 1))) (i 0) (s 0) (t0 (float-time))) (while (< i %d) (setq s (funcall f i) i (1+ i))) (princ (format \"BENCH_MS=%%.3f\\nBENCH_RESULT=%%S\\n\" (* (- (float-time) t0) 1000.0) s))))"
          (if zero-gc " gc-cons-threshold most-positive-fixnum" "")
          n))

(defun p4-bvr--mk-eval-int (n)
  (format "(progn (setq lexical-binding t gc-cons-threshold most-positive-fixnum) (let ((i 0) (s 0) (t0 (float-time))) (while (< i %d) (setq s (+ s (logand i 255)) i (1+ i))) (princ (format \"BENCH_MS=%%.3f\\nBENCH_RESULT=%%S\\n\" (* (- (float-time) t0) 1000.0) s))))" n))

(defun p4-bvr--mk-bc-b1 (n)
  (format "(progn (require 'bytecomp) (let ((f (byte-compile (lambda (x) (+ x 3)))) (drv (byte-compile (lambda (fn k) (let ((i 0) (s 0)) (while (< i k) (setq s (funcall fn i) i (1+ i))) s))))) (funcall drv f 100) (let ((t0 (float-time)) (r (funcall drv f %d))) (princ (format \"BENCH_MS=%%.3f\\nBENCH_RESULT=%%S\\n\" (* (- (float-time) t0) 1000.0) r)) (when (fboundp 'femacs-jit-status) (princ (format \"JIT_STAT=%%S\\n\" (femacs-jit-status)))))))" n))

(defun p4-bvr--mk-bc-b2 (n)
  (format "(progn (require 'bytecomp) (defun bvr--b2-fn (x) (+ x 3)) (byte-compile 'bvr--b2-fn) (let ((drv (byte-compile (lambda (k) (let ((i 0) (s 0)) (while (< i k) (setq s (bvr--b2-fn i) i (1+ i))) s))))) (funcall drv 100) (let ((t0 (float-time)) (r (funcall drv %d))) (princ (format \"BENCH_MS=%%.3f\\nBENCH_RESULT=%%S\\n\" (* (- (float-time) t0) 1000.0) r)) (when (fboundp 'femacs-jit-status) (princ (format \"JIT_STAT=%%S\\n\" (femacs-jit-status)))))))" n))

(defun p4-bvr--mk-bc-b4 (n)
  (format "(progn (require 'bytecomp) (let ((f (byte-compile (eval '(lambda (bvr--dyn-x) (+ bvr--dyn-x 3)) nil))) (drv (byte-compile (lambda (fn k) (let ((i 0) (s 0)) (while (< i k) (setq s (funcall fn i) i (1+ i))) s))))) (funcall drv f 100) (let ((t0 (float-time)) (r (funcall drv f %d))) (princ (format \"BENCH_MS=%%.3f\\nBENCH_RESULT=%%S\\n\" (* (- (float-time) t0) 1000.0) r)) (when (fboundp 'femacs-jit-status) (princ (format \"JIT_STAT=%%S\\n\" (femacs-jit-status)))))))" n))

(defun p4-bvr--mk-bc-b5 (n)
  (format "(progn (require 'bytecomp) (let ((drv (byte-compile (lambda (k) (let ((i 0) (s 0)) (while (< i k) (setq s (+ s i) i (1+ i))) s))))) (funcall drv 2000) (let ((t0 (float-time)) (r (funcall drv %d))) (princ (format \"BENCH_MS=%%.3f\\nBENCH_RESULT=%%S\\n\" (* (- (float-time) t0) 1000.0) r)))))" n))

(defun p4-bvr--check-gc (binary env-ov lines)
  (let* ((expr "(progn (setq lexical-binding t) (defun bvr--gc-loop (n) (let ((f (lambda (x) (+ x 1))) (i 0) (s 0)) (while (< i n) (setq s (funcall f i) i (1+ i))) s)) (femacs-gc-reset-stats) (let ((r (bvr--gc-loop 120000))) (princ (format \"BENCH_RESULT=%S\\nGC_STAT=%S\\n\" r (femacs-gc-stats)))))")
         (r (p4-bvr--eval-expr binary env-ov expr))
         (gc (plist-get r :gc))
         (recl (float (or (plist-get gc :minor-reclaimed) 0)))
         (prom (float (or (plist-get gc :minor-promoted) 0)))
         (maj (or (plist-get gc :major-completed) -1))
         (min-c (or (plist-get gc :minor-count) 0))
         (tot (+ recl prom))
         (pct (if (> tot 0.0) (* 100.0 (/ recl tot)) 0.0)))
    (unless (and (eql (plist-get r :result) 120000)
                 (= maj 0)
                 (> min-c 0)
                 (>= pct 98.0))
      (p4-bvr--die "%s default-GC telemetry failed: gc=%S reclaim=%.2f%%" binary gc pct))
    (push (format "  GC (%s): minor=%d major=%d reclaim=%.2f%%"
                  (file-name-nondirectory binary) min-c maj pct)
          lines)
    lines))

(defun p4-bvr--check-elisp-4core (elisp elisp-env lines)
  (let* ((expr "(progn (setq lexical-binding t) (require 'bytecomp) (require 'std/task) (defun bvr--par-work (n) (let ((f (lambda (x) (+ x 3))) (g (lambda (x) (+ x 5))) (i 0) (s 0)) (while (< i n) (setq s (+ s (car (cons (funcall f i) (funcall g i))))) (setq i (1+ i))) s)) (byte-compile 'bvr--par-work) (let* ((items (make-list 16 5000000)) (w0 (float-time)) (r1 (std-task-parallel-map #'bvr--par-work items 1)) (ms1 (* (- (float-time) w0) 1000.0)) (w1 (float-time)) (r4 (std-task-parallel-map #'bvr--par-work items 4)) (ms4 (* (- (float-time) w1) 1000.0))) (unless (equal r1 r4) (error \"4core result mismatch\")) (princ (format \"BENCH_RESULT=%S\\nPAR_STAT=(%.2f %.2f %.2f %S)\\n\" (car r4) ms1 ms4 (/ ms1 (max ms4 0.01)) (car r4)))))")
         (r (p4-bvr--eval-expr elisp elisp-env expr))
         (txt (plist-get r :stdout)))
    (unless (string-match "PAR_STAT=(\\([0-9.]+\\) \\([0-9.]+\\) \\([0-9.]+\\) \\([0-9]+\\))" txt)
      (p4-bvr--die "missing PAR_STAT from elisp 4-core scaling\noutput:\n%s" txt))
    (let ((ms1 (string-to-number (match-string 1 txt)))
          (ms4 (string-to-number (match-string 2 txt)))
          (sp (string-to-number (match-string 3 txt)))
          (val (string-to-number (match-string 4 txt))))
      (unless (>= sp 3.0)
        (p4-bvr--die "elisp 4-core No-GIL scaling %.2fx < 3.00x (w1=%.2fms w4=%.2fms)"
                     sp ms1 ms4))
      (push (format "  No-GIL 4-core std-task-parallel-map (elisp): w1=%.2fms w4=%.2fms speedup=%.2fx val=%d"
                    ms1 ms4 sp val)
            lines)
      lines)))

(defun p4-bvr--main (argv)
  (let* ((script-file (expand-file-name load-file-name))
         (repo (directory-file-name (file-name-directory (directory-file-name (file-name-directory script-file)))))
         (femacs (expand-file-name "build/terminal/port/src/emacs" repo))
         (elisp (expand-file-name "target/release/elisp" repo))
         (ref (or (getenv "FEMACS_REF_EMACS")
                  (cl-find-if #'file-executable-p '("/opt/homebrew/bin/emacs" "/usr/local/bin/emacs"))
                  (executable-find "emacs")
                  "/opt/homebrew/bin/emacs"))
         (cache-dir (expand-file-name "build/phase4-bench/elisp-cache" repo))
         (out-path nil)
         (args argv))
    (while args
      (let ((tok (pop args)))
        (cond
         ((equal tok "--femacs") (setq femacs (expand-file-name (pop args))))
         ((equal tok "--elisp") (setq elisp (expand-file-name (pop args))))
         ((equal tok "--ref") (setq ref (expand-file-name (pop args))))
         ((equal tok "--cache-dir") (setq cache-dir (expand-file-name (pop args))))
         ((equal tok "--out") (setq out-path (expand-file-name (pop args))))
         (t (p4-bvr--die "Unknown option: %s" tok)))))
    (dolist (bin (list femacs elisp ref))
      (unless (file-executable-p bin)
        (p4-bvr--die "Executable not found: %s" bin)))

    ;; Warm isolated `.pdmp` cache for `elisp` before timing.
    (make-directory cache-dir t)
    (let ((warm-res (p4-bvr--run elisp '("LC_ALL=C") (list "--cache-dir" cache-dir "cache" "warm" "--quiet"))))
      (unless (eql (plist-get warm-res :rc) 0)
        (p4-bvr--die "elisp cache warm failed (rc=%S)\n%s" (plist-get warm-res :rc) (plist-get warm-res :stdout))))

    (let* ((fe-jit1 '("FEMACS_JIT=1" "LC_ALL=C"))
           (fe-jit0 '("FEMACS_JIT=0" "LC_ALL=C"))
           (el-jit1 (list (concat "LISP_CACHE_DIR=" cache-dir) "LISP_NO_AUTO_WARM=1" "FEMACS_JIT=1" "LC_ALL=C"))
           (el-jit0 (list (concat "LISP_CACHE_DIR=" cache-dir) "LISP_NO_AUTO_WARM=1" "FEMACS_JIT=0" "LC_ALL=C"))
           (ref-env '("LC_ALL=C"))
           (lines nil)
           (delta-lines nil)
           (jit-lines nil)
           (enforce-abs (string-match-p "aarch64\\|arm64" system-configuration))
           (rows
            (list
             (list "Eval default-GC d60->120k (CPU)" 'delta (list 60000 120000) fe-jit1 el-jit1 7.5 0.50)
             (list "Eval default-GC d60->360k (CPU)" 'delta (list 60000 360000) fe-jit1 el-jit1 32.0 0.50)
             (list "Eval lexical 0-GC (600k)" 'inner (p4-bvr--mk-eval-lex-0gc 600000) fe-jit1 el-jit1 46.0 0.80)
             (list "Eval defun 0-GC (600k)" 'inner (p4-bvr--mk-eval-defun-0gc 600000) fe-jit1 el-jit1 40.0 0.78)
             (list "Eval dynamic default (600k)" 'inner (p4-bvr--mk-eval-dyn 600000 nil) fe-jit1 el-jit1 nil 0.76)
             (list "Eval dynamic 0-GC (600k)" 'inner (p4-bvr--mk-eval-dyn 600000 t) fe-jit1 el-jit1 nil 0.76)
             (list "Eval pure-int (600k)" 'inner (p4-bvr--mk-eval-int 600000) fe-jit1 el-jit1 nil 0.76)
             (list "Bytecode B1 funcall JIT=1 (5M)" 'inner (p4-bvr--mk-bc-b1 5000000) fe-jit1 el-jit1 20.0 0.40)
             (list "Bytecode B1 funcall JIT=0 (5M)" 'inner (p4-bvr--mk-bc-b1 5000000) fe-jit0 el-jit0 50.0 1.00)
             (list "Bytecode B2 defun JIT=1 (5M)" 'inner (p4-bvr--mk-bc-b2 5000000) fe-jit1 el-jit1 18.0 0.40)
             (list "Bytecode B2 defun JIT=0 (5M)" 'inner (p4-bvr--mk-bc-b2 5000000) fe-jit0 el-jit0 49.0 1.00)
             (list "Bytecode B4 dynamic JIT=1 (5M)" 'inner (p4-bvr--mk-bc-b4 5000000) fe-jit1 el-jit1 85.0 0.84)
             (list "Bytecode B5 pure-int JIT=1 (20M)" 'inner (p4-bvr--mk-bc-b5 20000000) fe-jit1 el-jit1 7.5 0.08)
             (list "Bytecode B5 pure-int JIT=0 (20M)" 'inner (p4-bvr--mk-bc-b5 20000000) fe-jit0 el-jit0 7.5 0.08))))
      (push "====================================================================================================" lines)
      (push (format "%-34s | %9s | %9s (%5s) | %9s (%5s) | %s"
                    "Benchmark" "Ref(ms)" "femacs" "F/R" "elisp" "E/R" "Status")
            lines)
      (push "-----------------------------------+-----------+-----------------+-----------------+-------" lines)
      (dolist (row rows)
        (let* ((label (nth 0 row))
               (kind (nth 1 row))
               (payload (nth 2 row))
               (fe-env (nth 3 row))
               (el-env (nth 4 row))
               (max-abs (nth 5 row))
               (max-ratio (nth 6 row))
               (m-ref (if (eq kind 'delta)
                          (p4-bvr--measure-eval-delta elisp ref ref-env (car payload) (cadr payload) 7)
                        (p4-bvr--measure-inner ref ref-env payload 5)))
               (m-fe (if (eq kind 'delta)
                         (p4-bvr--measure-eval-delta elisp femacs fe-env (car payload) (cadr payload) 7)
                       (p4-bvr--measure-inner femacs fe-env payload 5)))
               (m-el (if (eq kind 'delta)
                         (p4-bvr--measure-eval-delta elisp elisp el-env (car payload) (cadr payload) 7)
                       (p4-bvr--measure-inner elisp el-env payload 5)))
               (ms-ref (plist-get m-ref :ms))
               (ms-fe (plist-get m-fe :ms))
               (ms-el (plist-get m-el :ms))
               (r-fe (/ ms-fe (max ms-ref 0.01)))
               (r-el (/ ms-el (max ms-ref 0.01))))
          (unless (and (equal (plist-get m-fe :result) (plist-get m-ref :result))
                       (equal (plist-get m-el :result) (plist-get m-ref :result)))
            (p4-bvr--die "%s result mismatch: ref=%S femacs=%S elisp=%S"
                         label (plist-get m-ref :result) (plist-get m-fe :result) (plist-get m-el :result)))
          (when (and enforce-abs max-abs)
            (when (> ms-fe max-abs)
              (p4-bvr--die "%s femacs %.2fms exceeded abs limit %.2fms" label ms-fe max-abs))
            (when (> ms-el max-abs)
              (p4-bvr--die "%s elisp %.2fms exceeded abs limit %.2fms" label ms-el max-abs)))
          (when (> r-fe max-ratio)
            (p4-bvr--die "%s femacs ratio %.3fx exceeded %.3fx (fe=%.2f ref=%.2f)"
                         label r-fe max-ratio ms-fe ms-ref))
          (when (> r-el max-ratio)
            (p4-bvr--die "%s elisp ratio %.3fx exceeded %.3fx (el=%.2f ref=%.2f)"
                         label r-el max-ratio ms-el ms-ref))
          (push (format "%-34s | %9.2f | %9.2f (%4.2fx) | %9.2f (%4.2fx) | PASS"
                        label ms-ref ms-fe r-fe ms-el r-el)
                lines)
          (when (eq kind 'delta)
            (push (format "  Delta timing %s: ref cpu=%.2fms wall=%.2fms | femacs cpu=%.2fms wall=%.2fms | elisp cpu=%.2fms wall=%.2fms"
                          label ms-ref (plist-get m-ref :wall-ms)
                          ms-fe (plist-get m-fe :wall-ms)
                          ms-el (plist-get m-el :wall-ms))
                  delta-lines))
          (when (plist-get m-fe :jit)
            (push (format "  JIT (femacs | %s): %S" label (plist-get m-fe :jit)) jit-lines))
          (when (plist-get m-el :jit)
            (push (format "  JIT (elisp  | %s): %S" label (plist-get m-el :jit)) jit-lines))))
      (push "-----------------------------------+-----------+-----------------+-----------------+-------" lines)
      (dolist (dl (nreverse delta-lines))
        (push dl lines))
      (setq lines (p4-bvr--check-gc femacs fe-jit1 lines))
      (setq lines (p4-bvr--check-gc elisp el-jit1 lines))
      (dolist (jl (nreverse jit-lines))
        (push jl lines))
      (setq lines (p4-bvr--check-elisp-4core elisp el-jit1 lines))
      (push (format "  Host profile: %s (abs-cap=%s; ratio/GC/No-GIL gates enforced strictly)"
                    system-configuration (if enforce-abs "enforced" "arm64-only"))
            lines)
      (push "BENCH_VS_REFERENCE_VM_ALL_PASS" lines)
      (let ((report (mapconcat #'identity (nreverse lines) "\n")))
        (princ (concat report "\n"))
        (when out-path
          (make-directory (file-name-directory out-path) t)
          (with-temp-file out-path
            (insert report "\n")))))))

(when (and noninteractive
           load-file-name
           (let ((sc (cadr (or (member "--script" command-line-args)
                               (member "-scriptload" command-line-args)))))
             (and sc (equal (file-truename sc) (file-truename load-file-name)))))
  (let* ((raw command-line-args-left)
         (args (if (equal (car raw) "--") (cdr raw) raw)))
    (setq command-line-args-left nil)
    (p4-bvr--main args)))

(provide 'bench-vs-reference-vm)
;;; bench-vs-reference-vm.el ends here
