;;; check-android-apk.el --- Build and verify signed APK receipt via femacs-build -*- lexical-binding: t; -*-

;;; Commentary:
;; Pure Elisp replacement for tools/check-android-apk.py.

;;; Code:

(require 'std/json)
(require 'std/proc)

(defun check-android-apk--die (msg &rest args)
  "Print MSG formatted with ARGS to stderr and exit non-zero."
  (princ (concat (apply #'format msg args) "\n") #'external-debugging-output)
  (kill-emacs 1))

(when (and noninteractive
           load-file-name
           (let ((sc (cadr (or (member "--script" command-line-args)
                               (member "-scriptload" command-line-args)))))
             (and sc (equal (file-truename sc) (file-truename load-file-name)))))
  (let* ((raw command-line-args-left)
         (args (if (equal (car raw) "--") (cdr raw) raw))
         (script-file (expand-file-name load-file-name))
         (repo (directory-file-name (file-name-directory (directory-file-name (file-name-directory script-file)))))
         (keep nil)
         (native nil)
         (assets nil))
    (setq command-line-args-left nil)
    (while args
      (let ((tok (pop args)))
        (cond
         ((equal tok "--keep") (setq keep (pop args)))
         ((equal tok "--native") (setq native (pop args)))
         ((equal tok "--assets") (setq assets t))
         (t (check-android-apk--die "unknown option: %s" tok)))))
    (let ((cmd (list "run" "-q" "-p" "femacs-build" "--" "android" "package")))
      (when keep (setq cmd (append cmd (list "--out" keep))))
      (when native (setq cmd (append cmd (list "--native-so" native))))
      (when assets (setq cmd (append cmd (list "--assets"))))
      (let* ((res (std-proc-run "cargo" cmd (list (list "cwd" repo))))
             (code (or (gethash "code" res) 1))
             (stdout (or (gethash "stdout" res) ""))
             (stderr (or (gethash "stderr" res) "")))
        (unless (string-empty-p stderr)
          (princ stderr #'external-debugging-output))
        (when (/= code 0)
          (kill-emacs code))
        (condition-case err
            (let* ((report (std-json-parse stdout))
                   (signer (gethash "signer" report)))
              (unless (and (equal (gethash "schema" report) "femacs-android-package-v1")
                           (equal (gethash "status" report) "passed")
                           (null (gethash "errors" report))
                           (hash-table-p signer)
                           (eq (gethash "verified" signer) t))
                (error "Complete verified package receipt missing"))
              (princ (concat (std-json-stringify report t) "\n")))
          (error
           (check-android-apk--die "FAIL %s" (error-message-string err))))))))

(provide 'check-android-apk)
;;; check-android-apk.el ends here
