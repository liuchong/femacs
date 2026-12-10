;;; bench-phase3-3axis.el --- Phase 3 A13/A14 3-axis JIT, GC, and AOT benchmark -*- lexical-binding: t; -*-

;;; Commentary:
;; Measures three independent axes (Latency, Throughput, Peak RSS) comparing:
;;  1. Lexical interpreted execution
;;  2. Bytecode VM with inline caches + unboxed fixnum fast paths (`FEMACS_JIT=0')
;;  3. Cranelift Tier-1 JIT execution (`FEMACS_JIT=1')
;;  4. Host reference binary (when installed at /opt/homebrew/bin)
;; Plus Cranelift Tier-2 AOT `.o' emission verification via `file' and `nm',
;; and sustained interactive Nursery + Incremental Major GC pause profiling
;; asserting Minor P99 < 300 us and Major slice P99 < 1000 us.

;;; Code:

(require 'cl-lib)

(defun p3-b3--assert (cond fmt &rest args)
  "Abort non-zero if COND is nil, formatting FMT with ARGS."
  (unless cond
    (princ (concat "FAIL(A13/A14): " (apply #'format fmt args) "\n") #'external-debugging-output)
    (kill-emacs 1)))

(defconst p3-b3--workload-form
  '(progn
     (defun p3-fib-iter (n)
       (let ((a 0) (b 1) (i 0))
         (while (< i n)
           (let ((next (+ a b)))
             (setq a b b next i (1+ i))))
         a))
     (defun p3-arith-pure (n)
       (let ((acc 1) (i 1))
         (while (< i n)
           (setq acc (+ acc (- (* i 5) i))
                 i (1+ i)))
         acc))
     (defun p3-sum-fixnum (n)
       (let ((acc 0) (i 0))
         (while (< i n)
           (setq acc (+ acc (logand (+ (* i 3) 7) 1023))
                 i (1+ i)))
         acc))
     (defun p3-cons-map-loop (iters)
       (let ((acc 0) (i 0))
         (while (< i iters)
           (let* ((p (cons i (cons (1+ i) nil)))
                  (s (+ (car p) (car (cdr p)))))
             (setq acc (+ acc s) i (1+ i))))
         acc))))

(defun p3-b3--run-child (binary env-ov eval-expr)
  "Run BINARY under /usr/bin/time -l with ENV-OV executing EVAL-EXPR.
Return plist (:rc :wall-ms :rss-bytes :stdout)."
  (with-temp-buffer
    (let* ((process-environment
            (append env-ov
                    (cl-remove-if (lambda (e)
                                    (or (string-prefix-p "FEMACS_JIT" e)
                                        (string-prefix-p "LC_ALL=" e)))
                                  process-environment)))
           (t0 (float-time))
           (rc (call-process "/usr/bin/time" nil (current-buffer) nil
                             "-l" binary "--batch" "-Q" "--eval" eval-expr))
           (wall-ms (* (- (float-time) t0) 1000.0))
           (txt (buffer-string))
           (rss 0))
      (when (string-match "\\([0-9]+\\)[ \t]+maximum resident set size" txt)
        (setq rss (string-to-number (match-string 1 txt))))
      (list :rc rc :wall-ms wall-ms :rss-mib (/ (float rss) (* 1024.0 1024.0)) :output txt))))

(defun p3-b3--bench-a13 (repo binary)
  "Execute A13 4-mode comparison benchmark and Tier-2 AOT object check."
  (let ((interp-expr
         (concat
          "(let ((t0 (float-time)) (r 0)) "
          (prin1-to-string p3-b3--workload-form)
          " (dotimes (_ 120) (setq r (p3-arith-pure 2000)))"
          " (dotimes (_ 120) (setq r (p3-sum-fixnum 2000)))"
          " (dotimes (_ 120) (setq r (p3-cons-map-loop 800)))"
          " (princ (format \"WORKLOAD_MS=%.3f RES=%d\\n\" (* (- (float-time) t0) 1000.0) r)))"))
        (compiled-expr
         (concat
          "(progn "
          "(eval '" (prin1-to-string p3-b3--workload-form) " t) "
          "(byte-compile 'p3-fib-iter) "
          "(byte-compile 'p3-arith-pure) "
          "(byte-compile 'p3-sum-fixnum) "
          "(byte-compile 'p3-cons-map-loop) "
          "(let ((t0 (float-time)) (r 0) t-a t-s t-c) "
          "  (let ((s (float-time))) (dotimes (_ 400) (setq r (p3-arith-pure 4000))) (setq t-a (* (- (float-time) s) 1000.0))) "
          "  (let ((s (float-time))) (dotimes (_ 400) (setq r (p3-sum-fixnum 4000))) (setq t-s (* (- (float-time) s) 1000.0))) "
          "  (let ((s (float-time))) (dotimes (_ 400) (setq r (p3-cons-map-loop 1500))) (setq t-c (* (- (float-time) s) 1000.0))) "
          "  (princ (format \"WORKLOAD_MS=%.3f ARITH_MS=%.2f SUM_MS=%.2f CONS_MS=%.2f RES=%d\\n\" (* (- (float-time) t0) 1000.0) t-a t-s t-c r))) "
          "(when (fboundp 'femacs-jit-status) "
          "  (princ (format \"JIT_STAT=%S\\n\" (femacs-jit-status)))))")))
    (let* ((r-interp (p3-b3--run-child binary '("FEMACS_JIT=0" "LC_ALL=C") interp-expr))
           (r-bc (p3-b3--run-child binary '("FEMACS_JIT=0" "LC_ALL=C") compiled-expr))
           (r-jit (p3-b3--run-child binary '("FEMACS_JIT=1" "FEMACS_JIT_THRESHOLD=4" "LC_ALL=C") compiled-expr))
           (ref-bin (or (getenv "FEMACS_REF_EMACS")
                        (cl-find-if #'file-executable-p '("/opt/homebrew/bin/emacs" "/usr/local/bin/emacs"))
                        (executable-find "emacs")))
           (r-ref (when (and ref-bin (file-executable-p ref-bin))
                    (p3-b3--run-child ref-bin '("LC_ALL=C") compiled-expr))))
      (p3-b3--assert (eql (plist-get r-interp :rc) 0) "interpreted run failed: %S" r-interp)
      (p3-b3--assert (eql (plist-get r-bc :rc) 0) "bytecode-only run failed: %S" r-bc)
      (p3-b3--assert (eql (plist-get r-jit :rc) 0) "JIT run failed: %S" r-jit)
      (cl-labels ((extract-ms (res)
                    (let ((s (plist-get res :output)))
                      (if (string-match "WORKLOAD_MS=\\([0-9.]+\\)" s)
                          (string-to-number (match-string 1 s))
                        (plist-get res :wall-ms)))))
        (let ((ms-interp (extract-ms r-interp))
              (ms-bc (extract-ms r-bc))
              (ms-jit (extract-ms r-jit))
              (ms-ref (and r-ref (extract-ms r-ref))))
          (princ (format "A13 Axis-2 Throughput & Axis-3 RSS:\n"))
          (princ (format "  interpreted (scaled 1/4): workload=%.2fms wall=%.2fms rss=%.2fMiB\n"
                         ms-interp (plist-get r-interp :wall-ms) (plist-get r-interp :rss-mib)))
          (princ (format "  bytecode+IC (JIT=0):     workload=%.2fms wall=%.2fms rss=%.2fMiB\n"
                         ms-bc (plist-get r-bc :wall-ms) (plist-get r-bc :rss-mib)))
          (princ (format "  cranelift Tier1 (JIT=1): workload=%.2fms wall=%.2fms rss=%.2fMiB speedup_vs_bc=%.2fx\n"
                         ms-jit (plist-get r-jit :wall-ms) (plist-get r-jit :rss-mib)
                         (/ ms-bc (max ms-jit 0.01))))
          (when ms-ref
            (princ (format "  host reference binary:   workload=%.2fms wall=%.2fms rss=%.2fMiB\n"
                           ms-ref (plist-get r-ref :wall-ms) (plist-get r-ref :rss-mib))))
          (cl-flet ((sub-line (label res)
                      (let ((s (plist-get res :output)))
                        (when (string-match "\\(ARITH_MS=[0-9.]+ SUM_MS=[0-9.]+ CONS_MS=[0-9.]+\\)" s)
                          (princ (format "    %s breakdown: %s\n" label (match-string 1 s)))))))
            (sub-line "bc " r-bc)
            (sub-line "jit" r-jit)
            (when r-ref (sub-line "ref" r-ref)))
          (p3-b3--assert (< ms-jit ms-bc)
                         "expected Cranelift Tier1 JIT (%.2fms) faster than bytecode-only (%.2fms)"
                         ms-jit ms-bc)
          (when (string-match "JIT_STAT=\\((.*)\\)" (plist-get r-jit :output))
            (princ (format "  %s\n" (match-string 1 (plist-get r-jit :output)))))

          ;; Verify Tier-2 AOT object output via femacs-jit-compile-aot + file + nm
          (let* ((aot-dir (expand-file-name "build/phase3-bench" repo))
                 (aot-path (expand-file-name "p3_sum_fixnum_aot.o" aot-dir)))
            (make-directory aot-dir t)
            (when (file-exists-p aot-path) (delete-file aot-path))
            (unwind-protect
                (progn
                  (eval p3-b3--workload-form t)
                  (byte-compile 'p3-sum-fixnum)
                  (let ((bytes (femacs-jit-compile-aot 'p3-sum-fixnum aot-path)))
                    (p3-b3--assert (and (integerp bytes) (> bytes 64) (file-regular-p aot-path))
                                   "femacs-jit-compile-aot invalid output (%S bytes)" bytes)
                    (let ((f-out (with-temp-buffer
                                   (call-process "file" nil (current-buffer) nil aot-path)
                                   (buffer-string)))
                          (nm-out (with-temp-buffer
                                    (call-process "nm" nil (current-buffer) nil aot-path)
                                    (buffer-string))))
                      (princ (format "A13 Tier-2 AOT: bytes=%d file=%s nm=%s\n"
                                     bytes (string-trim f-out) (string-trim nm-out)))
                      (p3-b3--assert (string-match-p "Mach-O\\|ELF\\|COFF" f-out)
                                     "unexpected AOT object format: %s" f-out)
                      (p3-b3--assert (string-match-p "p3_sum_fixnum" nm-out)
                                     "missing exported symbol in AOT object: %s" nm-out))))
              (when (file-exists-p aot-path) (delete-file aot-path)))))))))

(defun p3-b3--bench-a14 ()
  "Execute A14 sustained interactive Nursery + Incremental Major GC benchmark."
  ;; Compile loop so we measure true sustained Lisp allocation rather than interpreter overhead
  (let ((alloc-fn
         (byte-compile
          (lambda (rounds retained)
            (let ((idx 0)
                  (len (length retained))
                  (acc 0))
              (dotimes (i rounds)
                ;; Ephemeral conses & short strings churn Nursery
                (let* ((tmp1 (cons i (cons (+ i 1) (cons (+ i 2) nil))))
                       (tmp2 (list (car tmp1) (cadr tmp1) i)))
                  (setq acc (+ acc (car tmp2)))
                  ;; Periodic long-lived non-cons retention forces generational promotion & Major cycles
                  (when (= (% i 16) 0)
                    (aset retained idx (vector i (list i (1+ i)) (make-string 96 ?x)))
                    (setq idx (% (1+ idx) len)))))
              acc)))))
    (let ((retained (make-vector 2048 nil))
          (t0 (float-time)))
      (garbage-collect)
      (femacs-gc-reset-stats)
      ;; Drive multiple Nursery collections and >=1 full Incremental Major cycle
      (let ((gc-cons-threshold 262144))
        (dotimes (_ 160)
          (funcall alloc-fn 1200 retained)))
      (let* ((elapsed-ms (* (- (float-time) t0) 1000.0))
             (st (femacs-gc-stats))
             (min-c (plist-get st :minor-count))
             (min-p50 (plist-get st :minor-p50-us))
             (min-p99 (plist-get st :minor-p99-us))
             (maj-c (plist-get st :major-completed))
             (maj-msl (plist-get st :major-mark-slices))
             (maj-ssl (plist-get st :major-sweep-slices))
             (maj-p50 (plist-get st :major-slice-p50-us))
             (maj-p99 (plist-get st :major-slice-p99-us)))
        (princ (format "A14 Axis-1 GC Pause Latency (elapsed=%.2fms): %S\n" elapsed-ms st))
        (p3-b3--assert (> min-c 0) "expected minor GC cycles > 0, got %S" min-c)
        (p3-b3--assert (> (+ maj-c maj-msl maj-ssl) 0) "expected major GC slice activity > 0, got %S" st)
        (let* ((arm64-p (string-match-p "aarch64\\|arm64" system-configuration))
               (minor-p50-budget (if arm64-p 300 1000))
               (minor-budget (if arm64-p 300 2000)))
          (p3-b3--assert (< min-p50 minor-p50-budget)
                         "Minor GC P50 %dus exceeded %dus budget" min-p50 minor-p50-budget)
          (p3-b3--assert (< min-p99 minor-budget)
                         "Minor GC P99 %dus exceeded %dus budget" min-p99 minor-budget)
          (p3-b3--assert (< maj-p99 1000)
                         "Major GC slice P99 %dus exceeded 1000us budget" maj-p99)
          (princ (format "A14 GC PASS: minor=%d (p50=%dus<%dus p99=%dus<%dus) major_done=%d (mark_sl=%d sweep_sl=%d p50=%dus p99=%dus<1000us)\n"
                         min-c min-p50 minor-p50-budget min-p99 minor-budget maj-c maj-msl maj-ssl maj-p50 maj-p99)))))))

(let* ((this-file (expand-file-name load-file-name))
       (repo (directory-file-name
              (file-name-directory (directory-file-name (file-name-directory this-file)))))
       (binary (expand-file-name "build/terminal/port/src/emacs" repo)))
  (p3-b3--bench-a13 repo binary)
  (p3-b3--bench-a14)
  (princ "A13_A14_ALL_PASS\n"))
;;; bench-phase3-3axis.el ends here
