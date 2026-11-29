;;; test-ert-harness.el --- Unit and component tests for ERT harness -*- lexical-binding: t; -*-

;;; Commentary:
;; Pure Elisp replacement for tools/test-ert-harness.py (T01-T16).

;;; Code:

(require 'cl-lib)
(require 'ert)
(require 'json)
(require 'std/fs)
(require 'std/json)
(require 'std/path)
(require 'std/proc)

(eval-and-compile
  (let* ((this (or load-file-name (bound-and-true-p byte-compile-current-file) buffer-file-name))
         (dir (if this (file-name-directory (expand-file-name this)) default-directory)))
    (add-to-list 'load-path dir)))

(require 'check-ert)
(require 'l5-sweep)

(defconst test-ert-harness--repo
  (directory-file-name
   (file-name-directory
    (directory-file-name
     (file-name-directory (file-truename (or load-file-name buffer-file-name)))))))

(defconst test-ert-harness--elisp-bin
  (or (getenv "FEMACS_ELISP")
      (let ((cand (std-path-join (list test-ert-harness--repo "build" "local-elisp" "elisp"))))
        (and (file-executable-p cand) cand))
      "elisp"))

(defconst test-ert-harness--transcript-mixed
  (concat
   "Running 4 tests (2026-10-24 17:00:00+0000, selector `(not (or (tag :expensive-test) (tag :unstable)))')\n"
   "   passed  1/4  ert-alpha-pass (0.001250 sec)\n"
   "Test ert-beta-fail backtrace:\n"
   "  signal(ert-test-failed (((should (= 1 2)) :form (= 1 2) :value nil)))\n"
   "Test ert-beta-fail condition:\n"
   "    (ert-test-failed\n"
   "     ((should (= 1 2)) :form (= 1 2) :value nil))\n"
   "   FAILED  2/4  ert-beta-fail (0.003400 sec) at lisp/emacs-lisp/ert-tests.el:42\n"
   "  skipped  3/4  ert-gamma-skip (0.000500 sec)\n"
   "   failed  4/4  ert-delta-xfail (0.002100 sec)\n\n"
   "Ran 4 tests, 2 results as expected, 1 unexpected, 1 skipped (2026-10-24 17:00:00+0000, 0.007250 sec)\n"
   "1 expected failures\n\n"
   "1 unexpected results:\n"
   "   FAILED  ert-beta-fail\n\n"
   "1 skipped results:\n"
   "  SKIPPED  ert-gamma-skip\n"))

(defconst test-ert-harness--transcript-clean-two
  (concat
   "Running 2 tests (2026-10-24 17:00:00+0000, selector `t')\n"
   "   passed  1/2  case-one (0.001000 sec)\n"
   "   passed  2/2  case-two (0.002000 sec)\n\n"
   "Ran 2 tests, 2 results as expected, 0 unexpected (2026-10-24 17:00:00+0000, 0.003000 sec)\n"))

(defconst test-ert-harness--transcript-zero
  (concat
   "Running 0 tests (2026-10-24 17:00:00+0000, selector `t')\n\n"
   "Ran 0 tests, 0 results as expected, 0 unexpected (2026-10-24 17:00:00+0000, 0.000100 sec)\n"))

(defun test-ert-harness--write-el-stub (path body)
  "Write executable sh wrapper invoking FEmacs elisp with inline script BODY."
  (let ((el (concat path ".el")))
    (make-directory (file-name-directory path) t)
    (std-fs-write-string el body nil)
    (std-fs-write-string path
                         (format "#!/bin/sh\nexec %s --batch -Q --script %s -- \"$@\"\n"
                                 test-ert-harness--elisp-bin el)
                         nil)
    (set-file-modes path #o755)
    path))

(ert-deftest test-ert-harness-T01-parse-mixed ()
  "T01: RunResult defaults and parse-result on mixed ERT transcript."
  (let ((def (check-ert--make-run-result)))
    (should (eql (check-ert-rr-ran def) 0))
    (should (eql (check-ert-rr-expected def) 0))
    (should (eql (check-ert-rr-unexpected def) 0))
    (should (= (hash-table-count (check-ert-rr-results def)) 0))
    (should (= (hash-table-count (check-ert-rr-test-seconds def)) 0))
    (should (= (check-ert-rr-elapsed-seconds def) 0.0)))
  (let ((r (check-ert-parse-result test-ert-harness--transcript-mixed 1 0.125)))
    (should (equal (check-ert-rr-status r) "ok"))
    (should (eql (check-ert-rr-ran r) 4))
    (should (eql (check-ert-rr-expected r) 2))
    (should (eql (check-ert-rr-unexpected r) 1))
    (should (equal (downcase (gethash "ert-alpha-pass" (check-ert-rr-results r))) "passed"))
    (should (equal (upcase (gethash "ert-beta-fail" (check-ert-rr-results r))) "FAILED"))
    (should (member (downcase (gethash "ert-gamma-skip" (check-ert-rr-results r))) '("skipped" "skip")))
    (should (member (downcase (gethash "ert-delta-xfail" (check-ert-rr-results r)))
                    '("failed" "expected-failure" "xfail"))))
  (let ((escaped (concat
                  "Running 1 tests (2026-10-24 17:00:00+0000, selector `t')\n"
                  "  skipped  1/1  ert-escaped\\name\\? (0.000200 sec)\n\n"
                  "Ran 1 tests, 0 results as expected, 0 unexpected, 1 skipped (2026-10-24, 0.000200 sec)\n")))
    (let ((p (check-ert-parse-result escaped 0 0.01)))
      (should (equal (check-ert-rr-status p) "ok"))
      (should (eql (check-ert-rr-ran p) 1))
      (should (gethash "ert-escaped\\name\\?" (check-ert-rr-results p))))))

(ert-deftest test-ert-harness-T02-parse-rejects-bad ()
  "T02: Reject missing detail lines, duplicates, contradictions, and crashes."
  (should (equal (check-ert-rr-status
                  (check-ert-parse-result
                   "Running 2 tests\n   passed  1/2  case-one (0.001000 sec)\nRan 2 tests, 2 results as expected, 0 unexpected (2026, 0.002 sec)\n"
                   0 0.02))
                 "incomplete"))
  (should (equal (check-ert-rr-status
                  (check-ert-parse-result
                   "Running 2 tests\n   passed  1/2  dup (0.001 sec)\n   passed  2/2  dup (0.001 sec)\nRan 2 tests, 2 results as expected, 0 unexpected (2026, 0.002 sec)\n"
                   0 0.02))
                 "incomplete"))
  (should (equal (check-ert-rr-status
                  (check-ert-parse-result
                   "Running 2 tests\n   passed  1/2  a (0.001 sec)\n   FAILED  2/2  b (0.001 sec)\nRan 2 tests, 2 results as expected, 0 unexpected (2026, 0.002 sec)\n"
                   0 0.02))
                 "incomplete"))
  (should (equal (check-ert-rr-status (check-ert-parse-result test-ert-harness--transcript-clean-two 1 0.02)) "crashed"))
  (should (member (check-ert-rr-status (check-ert-parse-result "Loading foo...\n" 0 0.01))
                  '("no-summary" "incomplete" "crashed")))
  (should (equal (check-ert-rr-status (check-ert-parse-result "Fatal error 11\n" -11 0.01)) "crashed")))

(ert-deftest test-ert-harness-T03-compare-identity-and-swaps ()
  "T03: Detect test name swaps and outcome swaps."
  (let* ((base (check-ert-parse-result test-ert-harness--transcript-clean-two 0 0.01))
         (ren (check-ert-parse-result (replace-regexp-in-string "case-two" "case-three" test-ert-harness--transcript-clean-two t t) 0 0.01))
         (v1 (car (check-ert-compare-results ren base))))
    (should (equal v1 "different")))
  (let* ((f1 (check-ert-parse-result "Running 2 tests\n   FAILED  1/2  case-one (0.001 sec)\n   passed  2/2  case-two (0.001 sec)\nRan 2 tests, 1 results as expected, 1 unexpected (2026, 0.002 sec)\n" 1 0.01))
         (f2 (check-ert-parse-result "Running 2 tests\n   passed  1/2  case-one (0.001 sec)\n   FAILED  2/2  case-two (0.001 sec)\nRan 2 tests, 1 results as expected, 1 unexpected (2026, 0.002 sec)\n" 1 0.01))
         (vb (car (check-ert-compare-results f1 f2))))
    (should (not (member vb '("same" "both-fail" "port-better")))))
  (let* ((base (check-ert-parse-result test-ert-harness--transcript-clean-two 0 0.01))
         (sk (check-ert-parse-result "Running 2 tests\n   passed  1/2  case-one (0.001 sec)\n  skipped  2/2  case-two (0.001 sec)\nRan 2 tests, 1 results as expected, 0 unexpected, 1 skipped (2026, 0.002 sec)\n" 0 0.01))
         (vc (car (check-ert-compare-results sk base))))
    (should (not (equal vc "same")))))

(ert-deftest test-ert-harness-T04-count-mismatch-and-xfail ()
  "T04: Reject count mismatch and accept identical expected failures."
  (let* ((two (check-ert-parse-result test-ert-harness--transcript-clean-two 0 0.01))
         (one (check-ert-parse-result "Running 1 tests\n   passed  1/1  case-one (0.001 sec)\nRan 1 tests, 1 results as expected, 0 unexpected (2026, 0.001 sec)\n" 0 0.01)))
    (should (not (equal (car (check-ert-compare-results one two)) "same"))))
  (let* ((xt "Running 2 tests\n   passed  1/2  case-one (0.001 sec)\n   failed  2/2  case-xfail (0.001 sec)\nRan 2 tests, 2 results as expected, 0 unexpected (2026, 0.002 sec)\n")
         (a (check-ert-parse-result xt 0 0.01))
         (b (check-ert-parse-result xt 0 0.01)))
    (should (equal (car (check-ert-compare-results a b)) "same"))))

(ert-deftest test-ert-harness-T05-zero-tests ()
  "T05: Zero tests classifies as zero-tests and fails gate."
  (let* ((z1 (check-ert-parse-result test-ert-harness--transcript-zero 0 0.01))
         (z2 (check-ert-parse-result test-ert-harness--transcript-zero 0 0.01))
         (v (car (check-ert-compare-results z1 z2))))
    (should (equal v "zero-tests"))
    (should (/= (check-ert-gate-exit (list v)) 0))))

(ert-deftest test-ert-harness-T06-status-propagation ()
  "T06: Propagate incomplete, crashed, and both-capped statuses."
  (let ((clean (check-ert-parse-result test-ert-harness--transcript-clean-two 0 0.01))
        (inc (check-ert--make-run-result :status "incomplete" :ran 2 :expected 2))
        (crash (check-ert--make-run-result :status "crashed"))
        (oom1 (check-ert--make-run-result :status "out-of-memory"))
        (oom2 (check-ert--make-run-result :status "out-of-memory")))
    (should (equal (car (check-ert-compare-results inc clean)) "incomplete"))
    (should (equal (car (check-ert-compare-results crash clean)) "crashed"))
    (should (equal (car (check-ert-compare-results oom1 oom2)) "both-capped"))))

(ert-deftest test-ert-harness-T07-verdict-classification ()
  "T07: Distinguish port-worse, port-better, and both-fail."
  (let ((clean (check-ert-parse-result test-ert-harness--transcript-clean-two 0 0.01))
        (fail1 (check-ert-parse-result "Running 2 tests\n   passed  1/2  case-one (0.001 sec)\n   FAILED  2/2  case-two (0.001 sec)\nRan 2 tests, 1 results as expected, 1 unexpected (2026, 0.002 sec)\n" 1 0.01)))
    (should (equal (car (check-ert-compare-results fail1 clean)) "port-worse"))
    (should (equal (car (check-ert-compare-results clean fail1)) "port-better"))
    (should (equal (car (check-ert-compare-results fail1 fail1)) "both-fail"))))

(ert-deftest test-ert-harness-T08-gate-exit ()
  "T08: Gate exit passes only non-empty same/port-better lists."
  (should (= (check-ert-gate-exit '("same")) 0))
  (should (= (check-ert-gate-exit '("same" "port-better")) 0))
  (should (/= (check-ert-gate-exit nil) 0))
  (dolist (bad '("zero-tests" "incomplete" "different" "both-fail" "port-worse" "crashed" "flaky" "both-capped" "unknown"))
    (should (/= (check-ert-gate-exit (list "same" bad)) 0))))

(ert-deftest test-ert-harness-T09-retry-retains-attempts ()
  "T09: Retries keep attempts, run reference, and never mask failed retry."
  (let* ((tmp (make-temp-file "ert-t09-" t))
         (pt (std-path-join (list tmp "test")))
         (rt (std-path-join (list tmp "ref-test")))
         (sf (std-path-join (list tmp "attempt.txt")))
         (mf (std-path-join (list tmp "mode.txt")))
         (rl (std-path-join (list tmp "ref.log")))
         (fp (std-path-join (list tmp "port-emacs")))
         (fr (std-path-join (list tmp "ref-emacs"))))
    (unwind-protect
        (progn
          (make-directory pt t)
          (make-directory rt t)
          (std-fs-write-string (std-path-join (list pt "sample-tests.el")) ";; sample\n" nil)
          (std-fs-write-string (std-path-join (list rt "sample-tests.el")) ";; sample\n" nil)
          (test-ert-harness--write-el-stub
           fp
           (concat
            "(require 'std/fs)\n"
            (format "(let* ((sf %S) (mode (string-trim (std-fs-read-string %S))) (n (if (file-exists-p sf) (1+ (string-to-number (std-fs-read-string sf))) 1)))\n" sf mf)
            "  (std-fs-write-string sf (number-to-string n) nil)\n"
            "  (cond ((= n 1) (princ \"Fatal crash\\n\") (kill-emacs 6))\n"
            (format "        ((equal mode \"clean\") (princ %S) (kill-emacs 0))\n" test-ert-harness--transcript-clean-two)
            "        (t (princ \"Running 2 tests\\n   passed  1/2  case-one (0.001 sec)\\n   FAILED  2/2  case-two (0.001 sec)\\nRan 2 tests, 1 results as expected, 1 unexpected (2026, 0.002 sec)\\n\") (kill-emacs 1))))\n"))
          (test-ert-harness--write-el-stub
           fr
           (concat
            "(require 'std/fs)\n"
            (format "(std-fs-write-string %S (concat (if (file-exists-p %S) (std-fs-read-string %S) \"\") \"ran\\n\") nil)\n" rl rl rl)
            (format "(princ %S)\n(kill-emacs 0)\n" test-ert-harness--transcript-clean-two)))
          (std-fs-write-string mf "clean" nil)
          (let ((ja (std-path-join (list tmp "a.json")))
                (ta (std-path-join (list tmp "a.tsv")))
                (check-ert-port-test pt)
                (check-ert-ref-test rt))
            (should (/= (check-ert-main (list "--glob" "sample-tests.el" "--retries" "1"
                                              "--port-prog" fp "--ref-prog" fr
                                              "--tsv" ta "--results-json" ja))
                        0))
            (should (file-regular-p rl))
            (let ((lines (split-string (string-trim (std-fs-read-string ta)) "\n")))
              (should (= (length lines) 2))
              (should (equal (nth 1 (split-string (nth 1 lines) "\t")) "flaky")))
            (let* ((data (std-json-parse (std-fs-read-string ja)))
                   (files (gethash "files" data))
                   (frec (if (vectorp files) (aref files 0) (car files))))
              (should (= (length (append (gethash "port_attempts" frec) nil)) 2))))
          (delete-file sf)
          (std-fs-write-string mf "fail" nil)
          (let ((jb (std-path-join (list tmp "b.json")))
                (tb (std-path-join (list tmp "b.tsv")))
                (check-ert-port-test pt)
                (check-ert-ref-test rt))
            (should (/= (check-ert-main (list "--glob" "sample-tests.el" "--retries" "1"
                                              "--port-prog" fp "--ref-prog" fr
                                              "--tsv" tb "--results-json" jb))
                        0))
            (let ((v (nth 1 (split-string (nth 1 (split-string (string-trim (std-fs-read-string tb)) "\n")) "\t"))))
              (should (member v '("port-worse" "crashed"))))))
      (delete-directory tmp t))))

(ert-deftest test-ert-harness-T10-collect-only-and-schema ()
  "T10: Strict fails zero-tests while --collect-only returns 0."
  (let* ((tmp (make-temp-file "ert-t10-" t))
         (pt (std-path-join (list tmp "test")))
         (rt (std-path-join (list tmp "ref-test")))
         (fp (std-path-join (list tmp "port-emacs")))
         (fr (std-path-join (list tmp "ref-emacs")))
         (tp (std-path-join (list tmp "out.tsv")))
         (jp (std-path-join (list tmp "out.json"))))
    (unwind-protect
        (progn
          (make-directory pt t)
          (make-directory rt t)
          (std-fs-write-string (std-path-join (list pt "zero-tests.el")) ";; z\n" nil)
          (std-fs-write-string (std-path-join (list rt "zero-tests.el")) ";; z\n" nil)
          (test-ert-harness--write-el-stub fp (format "(princ %S)\n(kill-emacs 0)\n" test-ert-harness--transcript-zero))
          (test-ert-harness--write-el-stub fr (format "(princ %S)\n(kill-emacs 0)\n" test-ert-harness--transcript-zero))
          (let ((check-ert-port-test pt)
                (check-ert-ref-test rt)
                (args (list "--glob" "zero-tests.el" "--port-prog" fp "--ref-prog" fr "--tsv" tp "--results-json" jp)))
            (should (/= (check-ert-main args) 0))
            (should (= (check-ert-main (append args '("--collect-only"))) 0))
            (let ((lines (split-string (string-trim (std-fs-read-string tp)) "\n")))
              (should (equal (nth 0 lines) "file\tverdict\tport_ran\tport_unexpected\tref_ran\tref_unexpected\tnote"))
              (should (equal (nth 1 (split-string (nth 1 lines) "\t")) "zero-tests")))))
      (delete-directory tmp t))))

(ert-deftest test-ert-harness-T11-T12-list-and-defaults ()
  "T11-T12: --list needs no binaries/git and default points to standalone port."
  (let* ((tmp (make-temp-file "ert-t11-" t))
         (td (std-path-join (list tmp "test"))))
    (unwind-protect
        (progn
          (make-directory (std-path-join (list td "lisp")) t)
          (make-directory (std-path-join (list td "manual")) t)
          (std-fs-write-string (std-path-join (list td "lisp" "good-tests.el")) ";; ok\n" nil)
          (std-fs-write-string (std-path-join (list td "manual" "ignored-tests.el")) ";; skip\n" nil)
          (let ((check-ert-port-test td)
                (check-ert-ref-test td))
            (should (= (check-ert-main (list "--list" "--port-prog" (std-path-join (list tmp "missing")) "--ref-prog" (std-path-join (list tmp "missing2")))) 0)))
          (should (not (file-exists-p (std-path-join (list tmp ".git"))))))
      (delete-directory tmp t)))
  (should (string-suffix-p "build/terminal/port/src/emacs" check-ert-port-prog))
  (should (not (fboundp 'ensure-port-tree-is-a-project-root))))

(ert-deftest test-ert-harness-T13-T16-l5-sweep ()
  "T13-T16: l5-sweep parsing, chunks, stress flag, and failure propagation."
  (should (equal (l5-sweep-parse-file-list "enumerated 2 file(s)\nlisp/a.el\nlisp/b.el\n")
                 '("lisp/a.el" "lisp/b.el")))
  (should (equal (l5-sweep-chunk-ranges 5 0 2) '((0 . 2) (2 . 4) (4 . 5))))
  (should-error (l5-sweep-chunk-ranges 5 0 0))
  (should-error (l5-sweep-chunk-ranges 5 -1 2))
  (let* ((base (std-path-join (list test-ert-harness--repo "build")))
         (_ (make-directory base t))
         (tmp (make-temp-file (std-path-join (list base "ert-t16-")) t))
         (td (std-path-join (list tmp "tools")))
         (out-norm (std-path-join (list tmp "out-norm")))
         (out-fail (std-path-join (list tmp "out-fail")))
         (stub-src (std-fs-read-string (std-path-join (list test-ert-harness--repo "tools" "l5-sweep.el")))))
    (unwind-protect
        (progn
          (make-directory td t)
          (std-fs-write-string (std-path-join (list td "l5-sweep.el")) stub-src nil)
          (std-fs-write-string
           (std-path-join (list td "check-ert.el"))
           (concat
            "(let ((args (if (equal (car command-line-args-left) \"--\") (cdr command-line-args-left) command-line-args-left)))\n"
            "  (setq command-line-args-left nil)\n"
            "  (if (member \"--list\" args)\n"
            "      (progn (princ \"lisp/first-tests.el\\nlisp/second-tests.el\\nlisp/third-tests.el\\n\") (kill-emacs 0))\n"
            "    (let* ((st-i (cl-position \"--start-at\" args :test #'equal))\n"
            "           (start (if st-i (string-to-number (nth (1+ st-i) args)) 0))\n"
            "           (mf-i (cl-position \"--max-files\" args :test #'equal))\n"
            "           (mf (if mf-i (string-to-number (nth (1+ mf-i) args)) 3))\n"
            "           (all-f '(\"lisp/first-tests.el\" \"lisp/second-tests.el\" \"lisp/third-tests.el\"))\n"
            "           (sel (cl-subseq all-f start (min (+ start mf) (length all-f))))\n"
            "           (tsv-i (cl-position \"--tsv\" args :test #'equal))\n"
            "           (tsv (and tsv-i (nth (1+ tsv-i) args)))\n"
            "           (js-i (cl-position \"--results-json\" args :test #'equal))\n"
            "           (js (and js-i (nth (1+ js-i) args)))\n"
            "           (fail-first (equal (getenv \"STUB_FAIL_FIRST\") \"1\")))\n"
            "      (when tsv (make-directory (file-name-directory tsv) t)\n"
            "        (with-temp-file tsv\n"
            "          (insert \"file\\tverdict\\tport_ran\\tport_unexpected\\tref_ran\\tref_unexpected\\tnote\\n\")\n"
            "          (dolist (f sel)\n"
            "            (let ((v (if (and fail-first (= start 0)) \"port-worse\" \"same\"))\n"
            "                  (u (if (and fail-first (= start 0)) 1 0)))\n"
            "              (insert (format \"%s\\t%s\\t2\\t%d\\t2\\t0\\t\\n\" f v u))))))\n"
            "      (when js (make-directory (file-name-directory js) t)\n"
            "        (with-temp-file js\n"
            "          (let ((rows (mapcar (lambda (f) (format \"{\\\"file\\\":\\\"%s\\\",\\\"verdict\\\":\\\"%s\\\"}\" f (if (and fail-first (= start 0)) \"port-worse\" \"same\"))) sel)))\n"
            "            (insert (format \"{\\\"files\\\":[%s]}\" (mapconcat #'identity rows \",\"))))))\n"
            "      (kill-emacs (if (and fail-first (= start 0)) 1 0)))))\n"))
          (let ((r1 (std-proc-run test-ert-harness--elisp-bin
                                  (list "--batch" "-Q" "--script" (std-path-join (list td "l5-sweep.el"))
                                        "--" "--chunk" "2" "--out" out-norm))))
            (should (eql (gethash "code" r1) 0)))
          (let ((env-ht (make-hash-table :test 'equal)))
            (puthash "STUB_FAIL_FIRST" "1" env-ht)
            (let ((r2 (std-proc-run test-ert-harness--elisp-bin
                                    (list "--batch" "-Q" "--script" (std-path-join (list td "l5-sweep.el"))
                                          "--" "--chunk" "1" "--out" out-fail)
                                    (list (cons "env" env-ht)))))
              (should (/= (gethash "code" r2) 0))
              (should (file-regular-p (std-path-join (list out-fail "ert-l5-chunk001.tsv"))))
              (should (file-regular-p (std-path-join (list out-fail "ert-l5-chunk002.tsv")))))))
      (delete-directory tmp t))))

(defun test-ert-harness-main (argv)
  "Run ERT suite with optional --json-out and -k PATTERN from ARGV."
  (let ((json-out nil)
        (pat nil)
        (args argv))
    (while args
      (let ((tok (pop args)))
        (cond
         ((equal tok "--json-out") (setq json-out (pop args)))
         ((member tok '("-k" "--pattern")) (setq pat (pop args)))
         (t (princ (format "Unknown option: %s\n" tok) #'external-debugging-output)
            (kill-emacs 2)))))
    (let* ((selector (if pat pat "^test-ert-harness-"))
           (stats (ert-run-tests-batch selector))
           (passed (ert-stats-completed-expected stats))
           (total (ert-stats-total stats))
           (unexpected (ert-stats-completed-unexpected stats))
           (summary (make-hash-table :test 'equal)))
      (puthash "suite" "test-ert-harness" summary)
      (puthash "total" total summary)
      (puthash "passed" passed summary)
      (puthash "failed" unexpected summary)
      (when json-out
        (make-directory (file-name-directory (expand-file-name json-out)) t)
        (std-fs-write-string json-out (concat (json-serialize summary) "\n") nil))
      (if (= unexpected 0) 0 1))))

(when (and noninteractive
           load-file-name
           (let ((sc (cadr (or (member "--script" command-line-args)
                               (member "-scriptload" command-line-args)))))
             (and sc (equal (file-truename sc) (file-truename load-file-name)))))
  (let* ((raw command-line-args-left)
         (args (if (equal (car raw) "--") (cdr raw) raw)))
    (setq command-line-args-left nil)
    (kill-emacs (test-ert-harness-main args))))

(provide 'test-ert-harness)
;;; test-ert-harness.el ends here
