#!/usr/bin/env -S elisp --batch -Q --script
;;; zig-linux-linker.el --- Filtered Zig CC linker wrapper -*- lexical-binding: t; -*-

;;; Commentary:
;; Keep argv literal; only the unsupported or deprecated linker hints are filtered.

;;; Code:

(require 'std/env)
(require 'std/proc)

(let* ((zig-env (std-env-get "ZIG"))
       (zig-prog (if (and zig-env (not (string-empty-p zig-env)))
                     zig-env
                   (executable-find "zig")))
       (triple-env (std-env-get "ZIG_TARGET"))
       (triple (if (and triple-env (not (string-empty-p triple-env)))
                   triple-env
                 "aarch64-linux-gnu"))
       (raw-args command-line-args-left)
       (argv (if (equal (car raw-args) "--") (cdr raw-args) raw-args))
       (kept nil))
  (setq command-line-args-left nil)
  (unless (and zig-prog (file-executable-p zig-prog))
    (princ "Zig is required; set ZIG or put zig on PATH\n" #'external-debugging-output)
    (kill-emacs 2))
  (dolist (arg argv)
    (unless (or (equal arg "--fix-cortex-a53-843419")
                (equal arg "-Wl,--fix-cortex-a53-843419")
                (equal arg "-Wl,-O1"))
      (push arg kept)))
  (let* ((res (std-proc-run zig-prog (append (list "cc" "-target" triple) (nreverse kept))))
         (out (gethash "stdout" res ""))
         (err (gethash "stderr" res ""))
         (code (or (gethash "code" res) 1)))
    (unless (string-empty-p out)
      (princ out))
    (unless (string-empty-p err)
      (princ err #'external-debugging-output))
    (kill-emacs code)))

;;; zig-linux-linker.el ends here
