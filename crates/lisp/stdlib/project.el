;;; project.el --- Minimal headless Project discovery API -*- lexical-binding: t; -*-

;;; Commentary:
;; Self-contained headless project discovery module for standalone `elisp'.
;; Supports `project-find-functions', VCS root discovery via `.git', and
;; `project-root' without GUI xref/vc/grep subsystems.

;;; Code:

(require 'cl-lib)

(defvar project-find-functions nil
  "Special hook run by `project-current' to detect the active project.")

(defun project-current (&optional _maybe-prompt dir)
  "Return the project instance containing DIR or `default-directory'."
  (let* ((start (file-name-as-directory
                 (expand-file-name (or dir default-directory))))
         (found (run-hook-with-args-until-success 'project-find-functions start)))
    (or found
        (let ((git-root (locate-dominating-file start ".git")))
          (when git-root
            (cons 'vc git-root))))))

(defun project-root (project)
  "Return root directory string of PROJECT."
  (let ((raw (cond
              ((stringp project) project)
              ((consp project)
               (let ((tail (cdr project)))
                 (cond
                  ((stringp tail) tail)
                  ((consp tail) (car tail))
                  ((stringp (car project)) (car project)))))
              (t nil))))
    (when raw
      (file-name-as-directory (expand-file-name raw)))))

(provide 'project)
;;; project.el ends here
