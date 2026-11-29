;;; local-acceptance.el --- Local artifact acceptance runner -*- lexical-binding: t; -*-

;;; Commentary:
;; Pure Elisp replacement for tools/local-acceptance.py.

;;; Code:

(require 'cl-lib)
(require 'json)
(require 'std/fs)
(require 'std/json)
(require 'std/path)
(require 'std/proc)

(defun local-acceptance-elisp-bin (repo)
  "Resolve active FEmacs elisp executable inside REPO."
  (or (getenv "FEMACS_ELISP")
      (let ((cand (std-path-join (list repo "build" "local-elisp" "elisp"))))
        (and (file-executable-p cand) cand))
      (executable-find "elisp")
      "elisp"))

(defun local-acceptance-fingerprints (paths-alist)
  "Compute SHA-256 and byte sizes for PATHS-ALIST."
  (let ((out (make-hash-table :test 'equal)))
    (dolist (pair paths-alist)
      (let* ((name (car pair))
             (abs (file-truename (expand-file-name (cdr pair)))))
        (unless (file-regular-p abs)
          (error "Missing requested product/input: %s" abs))
        (let ((attrs (file-attributes abs))
              (entry (make-hash-table :test 'equal)))
          (puthash "path" abs entry)
          (puthash "sha256" (secure-hash 'sha256 (std-fs-read-bytes abs)) entry)
          (puthash "bytes" (file-attribute-size attrs) entry)
          (puthash name entry out))))
    out))

(defun local-acceptance-run-check (repo name argv out &optional env-ov)
  "Run check NAME with ARGV in REPO writing evidence log into OUT."
  (when (or (string-empty-p name)
            (not (string-match-p "\\`[A-Za-z0-9_-]+\\'" name)))
    (error "Check name must be a simple evidence filename: %s" name))
  (make-directory out t)
  (let ((log (std-path-join (list out (concat name ".log")))))
    (when (file-exists-p log)
      (error "Check evidence already exists: %s" log))
    (let* ((prog (car argv))
           (rest (cdr argv))
           (env-ht (when env-ov
                     (if (hash-table-p env-ov) env-ov
                       (let ((h (make-hash-table :test 'equal)))
                         (dolist (pair env-ov)
                           (puthash (car pair) (cdr pair) h))
                         h))))
           (opts (append (list (cons "cwd" repo))
                         (when env-ht (list (cons "env" env-ht)))))
           (started (float-time))
           (res (condition-case err
                    (std-proc-run prog rest opts)
                  (error
                   (let ((tbl (make-hash-table :test 'equal)))
                     (puthash "code" 127 tbl)
                     (puthash "stdout" (error-message-string err) tbl)
                     (puthash "stderr" "" tbl)
                     tbl))))
           (elapsed (- (float-time) started))
           (code (or (gethash "code" res) 127))
           (combined (concat (or (gethash "stdout" res) "")
                             (or (gethash "stderr" res) "")))
           (row (make-hash-table :test 'equal)))
      (std-fs-write-string log combined nil)
      (puthash "id" name row)
      (puthash "passed" (if (eql code 0) t :false) row)
      (puthash "exit_code" code row)
      (puthash "seconds" elapsed row)
      (puthash "log" log row)
      (puthash "argv" (vconcat argv) row)
      row)))

(defun local-acceptance-user-init-workflow (binary work &optional gui)
  "Run actual interactive startup workflow under PTY for BINARY in WORK."
  (let* ((abs-work (directory-file-name (expand-file-name work))))
    (when (file-exists-p abs-work)
      (error "Work directory already exists: %s" abs-work))
    (let* ((home (std-path-join (list abs-work "home")))
           (cfg (std-path-join (list home ".emacs.d")))
           (trace (std-path-join (list abs-work "trace.txt")))
           (receipt (std-path-join (list abs-work "startup.json")))
           (log-file (std-path-join (list abs-work "output.log")))
           (append-form (lambda (label)
                          (format "(write-region \"%s\\n\" nil %s t 'silent)\n"
                                  label (json-serialize trace))))
           (argv (append (list (file-truename (expand-file-name binary))
                               "--no-site-file" "--no-site-lisp"
                               "--init-directory" cfg)
                         (unless gui '("-nw"))))
           (result (make-hash-table :test 'equal))
           (started (float-time))
           (out-buf "")
           (done nil)
           (exit-code nil)
           (proc nil))
      (make-directory cfg t)
      (std-fs-write-string (std-path-join (list cfg "early-init.el"))
                           (funcall append-form "early-init") nil)
      (std-fs-write-string (std-path-join (list cfg "custom.el"))
                           (concat "(setq femacs-startup-custom-value 731)\n"
                                   (funcall append-form "custom")) nil)
      (std-fs-write-string
       (std-path-join (list cfg "init.el"))
       (concat (funcall append-form "init")
               "(setq inhibit-startup-screen t initial-scratch-message nil)\n"
               (format "(setq custom-file %s)\n(load custom-file nil nil)\n"
                       (json-serialize (std-path-join (list cfg "custom.el"))))
               "(require 'json)\n"
               "(add-hook 'emacs-startup-hook\n (lambda ()\n"
               (funcall append-form "startup-hook")
               (format "(with-temp-file %s\n" (json-serialize receipt))
               " (insert (json-encode `((custom . ,femacs-startup-custom-value)\n"
               " (native . ,(if window-system (symbol-name window-system) \"terminal\"))\n"
               " (pid . ,(emacs-pid))))))\n"
               "(run-with-timer 0.3 nil (lambda () (kill-emacs 0)))))\n")
       nil)
      (puthash "id" (if gui "gui-user-init" "terminal-user-init") result)
      (puthash "passed" :false result)
      (puthash "argv" (vconcat argv) result)
      (let ((process-environment
             (append (list (concat "HOME=" home) "TERM=xterm-256color" "LC_ALL=en_US.UTF-8")
                     (cl-remove-if (lambda (e)
                                     (or (string-prefix-p "EMACSLOADPATH=" e)
                                         (string-prefix-p "EMACSDATA=" e)
                                         (string-prefix-p "EMACSDOC=" e)
                                         (string-prefix-p "HOME=" e)))
                                   process-environment))))
        (unwind-protect
            (condition-case err
                (progn
                  (setq proc (make-process
                              :name "user-init-pty"
                              :command argv
                              :connection-type 'pty
                              :coding 'no-conversion
                              :filter (lambda (_p chunk) (setq out-buf (concat out-buf chunk)))
                              :sentinel (lambda (p _ev)
                                          (when (memq (process-status p) '(exit signal))
                                            (setq done t exit-code (process-exit-status p))))))
                  (let ((deadline (+ (float-time) 20.0)))
                    (while (and (not done) (< (float-time) deadline))
                      (accept-process-output proc 0.05)))
                  (unless done
                    (error "Interactive init startup did not finish"))
                  (let* ((state (std-json-parse (std-fs-read-string receipt)))
                         (actual (split-string (std-fs-read-string trace) "\n" t))
                         (ok (and (eql exit-code 0)
                                  (eql (gethash "custom" state) 731)
                                  (equal (gethash "native" state) (if gui "ns" "terminal"))
                                  (equal actual '("early-init" "init" "custom" "startup-hook")))))
                    (puthash "state" state result)
                    (puthash "trace" (vconcat actual) result)
                    (puthash "passed" (if ok t :false) result)))
              (error (puthash "error" (error-message-string err) result)))
          (when (and proc (process-live-p proc))
            (ignore-errors (delete-process proc)))
          (ignore-errors (std-fs-write-string log-file out-buf nil))
          (puthash "exit_code" exit-code result)
          (puthash "seconds" (- (float-time) started) result)
          (std-fs-write-string (std-path-join (list abs-work "results.json"))
                               (concat (json-serialize result) "\n") nil)))
      result)))

(when (and noninteractive
           load-file-name
           (let ((sc (cadr (or (member "--script" command-line-args)
                               (member "-scriptload" command-line-args)))))
             (and sc (equal (file-truename sc) (file-truename load-file-name)))))
  (let* ((raw command-line-args-left)
         (args (if (equal (car raw) "--") (cdr raw) raw))
         (script-file (expand-file-name load-file-name))
         (repo (directory-file-name (file-name-directory (directory-file-name (file-name-directory script-file)))))
         (terminal (std-path-join (list repo "build" "terminal" "port" "src" "emacs")))
         (app (std-path-join (list repo "dist" "macos" "Femacs.app")))
         (out nil)
         (gui nil)
         (ime nil)
         (sender nil)
         (sources nil))
    (setq command-line-args-left nil)
    (while args
      (let ((tok (pop args)))
        (cond
         ((equal tok "--terminal") (setq terminal (pop args)))
         ((equal tok "--app") (setq app (pop args)))
         ((equal tok "--out") (setq out (pop args)))
         ((equal tok "--gui") (setq gui t))
         ((equal tok "--ime") (setq ime t))
         ((equal tok "--sender") (setq sender (pop args)))
         ((equal tok "--sources") (setq sources (pop args)))
         (t (princ (format "Unknown option: %s\n" tok) #'external-debugging-output)
            (kill-emacs 2)))))
    (unless out (error "--out is required"))
    (let* ((abs-out (directory-file-name (expand-file-name out)))
           (rows nil)
           (started (float-time))
           (elisp-bin (local-acceptance-elisp-bin repo))
           (report (make-hash-table :test 'equal)))
      (when (file-exists-p abs-out) (error "Output already exists: %s" abs-out))
      (make-directory abs-out t)
      (make-directory (std-path-join (list abs-out "home")) t)
      (condition-case err
          (let* ((abs-term (file-truename (expand-file-name terminal)))
                 (abs-app (file-truename (expand-file-name app)))
                 (gui-bin (std-path-join (list abs-app "Contents" "MacOS" "Femacs")))
                 (paths (list
                         (cons "terminal" abs-term)
                         (cons "terminal_dump" (concat (file-name-sans-extension abs-term) ".pdmp"))
                         (cons "gui" gui-bin)
                         (cons "gui_dump" (std-path-join (list abs-app "Contents" "Resources" "libexec" "Femacs.pdmp")))
                         (cons "toolchain" (std-path-join (list repo "rust-toolchain.toml")))
                         (cons "terminal_config" (std-path-join (list repo "build-support" "macos" "terminal" "config.json")))
                         (cons "cocoa_config" (std-path-join (list repo "build-support" "macos" "cocoa" "config.json")))))
                 (env-ov (list (cons "HOME" (std-path-join (list abs-out "home")))
                               (cons "LC_ALL" "C")
                               (cons "FEMACS_ELISP" elisp-bin)))
                 (edit "(progn (with-temp-buffer (insert \"你好 abc\") (goto-char (point-min)) (forward-char 2) (unless (= (point) 3) (error \"Unicode movement failed\"))) (princ \"owned batch ok\"))"))
            (when (or gui ime)
              (unless sender (error "--sender required for requested native input layer"))
              (setq paths (append paths (list (cons "sender" sender)))))
            (when ime
              (unless sources (error "--sources required for requested IME layer"))
              (setq paths (append paths (list (cons "sources" sources)))))
            (puthash "products" (local-acceptance-fingerprints paths) report)
            (let ((chk (lambda (n cmd) (push (local-acceptance-run-check repo n cmd abs-out env-ov) rows))))
              (funcall chk "root-inputs" (list elisp-bin "--batch" "-Q" "--script" "tools/test-repository-bootstrap.el"))
              (funcall chk "ert-components" (list elisp-bin "--batch" "-Q" "--script" "tools/test-ert-harness.el" "--" "--json-out" (std-path-join (list abs-out "ert-components.json"))))
              (funcall chk "acceptance-components" (list elisp-bin "--batch" "-Q" "--script" "tools/test-macos-stability.el"))
              (funcall chk "bundle-signature" (list "codesign" "--verify" "--deep" "--strict" abs-app))
              (funcall chk "terminal-batch" (list abs-term "-Q" "--batch" "--eval" edit))
              (funcall chk "gui-batch" (list gui-bin "-Q" "--batch" "--eval" edit))
              (push (local-acceptance-user-init-workflow abs-term (std-path-join (list abs-out "terminal-user-init"))) rows)
              (when gui
                (push (local-acceptance-user-init-workflow gui-bin (std-path-join (list abs-out "gui-user-init")) t) rows)
                (funcall chk "gui-background-gc" (list elisp-bin "--batch" "-Q" "--script" "tools/test-macos-background-gc.el" "--" "--binary" gui-bin "--out" (std-path-join (list abs-out "gui-background-gc")))))
              (funcall chk "terminal-keys" (list elisp-bin "--batch" "-Q" "--script" "tools/test-macos-delivery.el" "--" "--binary" abs-term "--out" (std-path-join (list abs-out "terminal-keys"))))
              (when gui
                (funcall chk "gui-keys" (list elisp-bin "--batch" "-Q" "--script" "tools/test-macos-delivery.el" "--" "--binary" gui-bin "--gui" "--event-sender" sender "--out" (std-path-join (list abs-out "gui-keys")))))
              (when ime
                (funcall chk "ime" (list elisp-bin "--batch" "-Q" "--script" "tools/test-macos-ime.el" "--" "--binary" gui-bin "--sender" sender "--sources" sources "--mode" "all" "--out" (std-path-join (list abs-out "ime")))))))
        (error (puthash "error" (error-message-string err) report)))
      (setq rows (nreverse rows))
      (let ((passed (and rows (cl-every (lambda (r) (eq (gethash "passed" r) t)) rows))))
        (puthash "passed" (if passed t :false) report)
        (puthash "checks" (vconcat rows) report)
        (puthash "seconds" (- (float-time) started) report)
        (std-fs-write-string (std-path-join (list abs-out "results.json"))
                             (concat (json-serialize report) "\n") nil)
        (princ (concat (json-serialize report) "\n"))
        (unless passed (kill-emacs 1))))))

(provide 'local-acceptance)
;;; local-acceptance.el ends here
