;;; android-readiness.el --- Judge product-bound Android readiness receipts -*- lexical-binding: t; -*-

;;; Commentary:
;; Pure Elisp replacement for tools/android-readiness.py.

;;; Code:

(eval-and-compile
  (let ((this (or load-file-name (bound-and-true-p byte-compile-current-file))))
    (when this
      (add-to-list 'load-path (directory-file-name (file-name-directory (expand-file-name this)))))))
(require 'android-device)

(defun android-readiness-check (&optional receipt-path apk so require-pass repo)
  "Evaluate RECEIPT-PATH against APK and SO; return exit code 0 or 1."
  (let* ((repo-root (or repo
                        (directory-file-name
                         (file-name-directory
                          (directory-file-name
                           (file-name-directory (file-truename (or load-file-name buffer-file-name default-directory))))))))
         (result (make-hash-table :test 'equal)))
    (puthash "passed" :false result)
    (puthash "errors" ["current --receipt, --apk and --so are required"] result)
    (when (and receipt-path apk so)
      (condition-case err
          (setq result (android-device-judge
                        repo-root
                        (android-device-load-receipt receipt-path)
                        apk so))
        (error
         (let ((r (make-hash-table :test 'equal)))
           (puthash "passed" :false r)
           (puthash "errors" (vector (error-message-string err)) r)
           (setq result r)))))
    (let ((passed (eq (gethash "passed" result) t)))
      (princ (format "%s: %s\n" (if passed "MET" "NOT MET") (json-serialize result)))
      (if (and require-pass (not passed)) 1 0))))

(when (and noninteractive
           load-file-name
           (let ((sc (cadr (or (member "--script" command-line-args)
                               (member "-scriptload" command-line-args)))))
             (and sc (equal (file-truename sc) (file-truename load-file-name)))))
  (let* ((raw command-line-args-left)
         (args (if (equal (car raw) "--") (cdr raw) raw))
         (script-file (expand-file-name load-file-name))
         (repo (directory-file-name (file-name-directory (directory-file-name (file-name-directory script-file)))))
         (receipt-path nil)
         (apk nil)
         (so nil)
         (require-pass nil))
    (setq command-line-args-left nil)
    (while args
      (let ((tok (pop args)))
        (cond
         ((equal tok "--receipt") (setq receipt-path (pop args)))
         ((equal tok "--apk") (setq apk (pop args)))
         ((equal tok "--so") (setq so (pop args)))
         ((equal tok "--require") (setq require-pass t))
         (t (princ (format "unknown option: %s\n" tok) #'external-debugging-output)
            (kill-emacs 2)))))
    (let ((rc (android-readiness-check receipt-path apk so require-pass repo)))
      (when (/= rc 0) (kill-emacs rc)))))

(provide 'android-readiness)
;;; android-readiness.el ends here
