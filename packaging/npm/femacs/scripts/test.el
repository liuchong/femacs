;;; test.el --- Build and run npm installer test bundle -*- lexical-binding: t; -*-

;;; Commentary:
;; Runs scripts/build.el, compiles test/installer.test.eli via eliscript + bun,
;; and executes it under node, replacing scripts/test.sh.

;;; Code:

(require 'std/env)
(require 'std/fs)
(require 'std/path)
(require 'std/proc)

(defun npm-test--die (msg &rest args)
  "Print formatted MSG with ARGS to stderr and exit non-zero."
  (princ (concat (apply #'format msg args) "\n") #'external-debugging-output)
  (kill-emacs 1))

(defun npm-test--run (cwd program &rest args)
  "Execute PROGRAM with ARGS inside CWD, forwarding output and failing on error."
  (let ((res (std-proc-run program args (list (list "cwd" cwd)))))
    (let ((out (gethash "stdout" res ""))
          (err (gethash "stderr" res "")))
      (unless (string-empty-p out)
        (princ out))
      (unless (string-empty-p err)
        (princ err #'external-debugging-output)))
    (unless (gethash "ok" res)
      (npm-test--die "femacs test: command failed (%s): %s %s"
                     (gethash "code" res) program (mapconcat #'identity args " ")))))

(let* ((script (expand-file-name (or load-file-name "scripts/test.el")))
       (scripts-dir (directory-file-name (file-name-directory script)))
       (root-dir (directory-file-name (file-name-directory scripts-dir)))
       (build-script (std-path-join (list scripts-dir "build.el")))
       (self-bin (car command-line-args))
       (env-eli (std-env-get "ELISCRIPT_BIN"))
       (eliscript-bin (if (and env-eli (not (string-empty-p env-eli)))
                          env-eli
                        (std-path-join (list root-dir "node_modules" ".bin" "eliscript"))))
       (env-bun (std-env-get "BUN"))
       (home-bun (let ((home (std-env-get "HOME")))
                   (and home (not (string-empty-p home))
                        (std-path-join (list home ".bun" "bin" "bun")))))
       (bun-bin (cond
                 ((and env-bun (not (string-empty-p env-bun))) env-bun)
                 ((executable-find "bun"))
                 ((and home-bun (file-executable-p home-bun)) home-bun)))
       (node-bin (or (executable-find "node") "node"))
       (tmp-test (std-path-join (list root-dir ".tmp" "installer.test.mjs")))
       (bundle (std-path-join (list root-dir ".tmp" "installer.test.bundle.mjs"))))
  (npm-test--run root-dir self-bin "--batch" "-Q" "--script" build-script)
  (unless (and bun-bin (file-executable-p bun-bin))
    (npm-test--die "femacs test: bun is required to bundle Eliscript tests"))
  (npm-test--run root-dir eliscript-bin
                 "-o" tmp-test
                 (std-path-join (list root-dir "test" "installer.test.eli")))
  (npm-test--run root-dir bun-bin
                 "build" tmp-test
                 "--target=node" "--format=esm"
                 (concat "--outfile=" bundle))
  (npm-test--run root-dir node-bin bundle))

;;; test.el ends here
