;;; build.el --- Build zero-dependency npm package from Eliscript sources -*- lexical-binding: t; -*-

;;; Commentary:
;; Compiles packaging/npm/femacs/src/*.eli via eliscript and bundles standalone
;; ESM artifacts with bun, replacing scripts/build.sh.

;;; Code:

(require 'cl-lib)
(require 'std/env)
(require 'std/fs)
(require 'std/path)
(require 'std/proc)

(defun npm-build--die (msg &rest args)
  "Print formatted MSG with ARGS to stderr and exit non-zero."
  (princ (concat (apply #'format msg args) "\n") #'external-debugging-output)
  (kill-emacs 1))

(defun npm-build--run (cwd program &rest args)
  "Execute PROGRAM with ARGS inside CWD, failing with output on non-zero exit."
  (let ((res (std-proc-run program args (list (list "cwd" cwd)))))
    (unless (gethash "ok" res)
      (let ((out (gethash "stdout" res ""))
            (err (gethash "stderr" res "")))
        (unless (string-empty-p out)
          (princ out #'external-debugging-output))
        (unless (string-empty-p err)
          (princ err #'external-debugging-output)))
      (npm-build--die "femacs build: command failed (%s): %s %s"
                      (gethash "code" res) program (mapconcat #'identity args " ")))))

(defun npm-build--resolve-bun ()
  "Locate the bun binary from $BUN, PATH, or $HOME/.bun/bin/bun."
  (let* ((env-bun (std-env-get "BUN"))
         (home-bun (let ((home (std-env-get "HOME")))
                     (and home (not (string-empty-p home))
                          (std-path-join (list home ".bun" "bin" "bun")))))
         (candidate (cond
                     ((and env-bun (not (string-empty-p env-bun))) env-bun)
                     ((executable-find "bun"))
                     ((and home-bun (file-executable-p home-bun)) home-bun))))
    (unless (and candidate (file-executable-p candidate))
      (npm-build--die
       "femacs build: bun is required during prepack to inline eliscript/runtime"))
    candidate))

(let* ((script (expand-file-name (or load-file-name "scripts/build.el")))
       (scripts-dir (directory-file-name (file-name-directory script)))
       (root-dir (directory-file-name (file-name-directory scripts-dir)))
       (env-eli (std-env-get "ELISCRIPT_BIN"))
       (eliscript-bin (if (and env-eli (not (string-empty-p env-eli)))
                          env-eli
                        (std-path-join (list root-dir "node_modules" ".bin" "eliscript"))))
       (bun-bin (npm-build--resolve-bun))
       (tmp-dir (std-path-join (list root-dir ".tmp")))
       (tmp-bin (std-path-join (list tmp-dir "bin")))
       (dist-dir (std-path-join (list root-dir "dist")))
       (dist-bin (std-path-join (list dist-dir "bin"))))
  (unless (file-executable-p eliscript-bin)
    (npm-build--die
     "femacs build: missing eliscript compiler at %s (run npm install first)"
     eliscript-bin))
  (std-fs-rm-rf tmp-dir)
  (std-fs-rm-rf dist-dir)
  (std-fs-mkdir-p tmp-bin)
  (std-fs-mkdir-p dist-bin)

  (dolist (spec '(("src/index.eli" . ".tmp/index.mjs")
                  ("src/postinstall.eli" . ".tmp/postinstall.mjs")
                  ("src/bin/elisp.eli" . ".tmp/bin/elisp.mjs")
                  ("src/bin/femacs.eli" . ".tmp/bin/femacs.mjs")
                  ("src/bin/fe.eli" . ".tmp/bin/fe.mjs")))
    (npm-build--run root-dir eliscript-bin
                    "-o" (std-path-join (list root-dir (cdr spec)))
                    (std-path-join (list root-dir (car spec)))))

  (dolist (name '("index.mjs" "postinstall.mjs"))
    (npm-build--run root-dir bun-bin
                    "build" (std-path-join (list tmp-dir name))
                    "--target=node" "--format=esm" "--minify"
                    (concat "--outfile=" (std-path-join (list dist-dir name)))))

  (dolist (cmd '("elisp" "femacs" "fe"))
    (let ((raw (std-path-join (list dist-bin (concat cmd ".raw.mjs"))))
          (out (std-path-join (list dist-bin (concat cmd ".mjs")))))
      (npm-build--run root-dir bun-bin
                      "build" (std-path-join (list tmp-bin (concat cmd ".mjs")))
                      "--target=node" "--format=esm" "--minify"
                      (concat "--outfile=" raw))
      (std-fs-write-bytes out (concat "#!/usr/bin/env node\n" (std-fs-read-bytes raw)) t)
      (std-fs-rm-rf raw)
      (set-file-modes out #o755)))

  (dolist (path (std-fs-walk dist-dir))
    (when (file-regular-p path)
      (let ((content (std-fs-read-string path)))
        (when (string-match-p "\\(from\\|import\\)[ \t]*['\"]eliscript/" content)
          (npm-build--die "femacs build: bundled dist/ still imports external eliscript runtime!")))))

  (let ((idx-sz (nth 7 (file-attributes (std-path-join (list dist-dir "index.mjs")))))
        (cli-sz (nth 7 (file-attributes (std-path-join (list dist-bin "elisp.mjs"))))))
    (princ (format "femacs build: OK (index.mjs:%s elisp.mjs:%s)\n" idx-sz cli-sz))))

;;; build.el ends here
