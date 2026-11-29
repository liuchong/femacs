;;; test-macos-drag.el --- External Finder drag-and-drop acceptance helpers -*- lexical-binding: t; -*-

;;; Commentary:
;; Pure Elisp replacement for tools/test-macos-drag.py.

;;; Code:

(require 'cl-lib)
(require 'std/fs)
(require 'std/json)
(require 'std/path)

(defconst test-macos-drag-schema "femacs-macos-external-drag-v1")
(defconst test-macos-drag-target-title "Femacs Drag Target")

(defun test-macos-drag-new-output (repo path)
  "Create fresh output directory PATH under REPO avoiding emacs/."
  (let* ((abs (if (file-name-absolute-p path) path (std-path-join (list repo path))))
         (resolved (file-truename (directory-file-name (expand-file-name abs))))
         (ref (file-truename (directory-file-name (std-path-join (list repo "emacs"))))))
    (when (or (equal resolved ref)
              (string-prefix-p (file-name-as-directory ref) resolved))
      (error "Output must not be inside read-only reference tree"))
    (when (or (file-symlink-p abs) (file-exists-p resolved))
      (error "Output already exists: %s" path))
    (make-directory resolved t)
    resolved))

(defun test-macos-drag-sha256-file (path)
  "Return file identity map for PATH."
  (let ((abs (expand-file-name path)))
    (unless (file-regular-p abs)
      (error "Missing product file: %s" path))
    (let ((attrs (file-attributes abs))
          (tbl (make-hash-table :test 'equal)))
      (puthash "path" abs tbl)
      (puthash "bytes" (file-attribute-size attrs) tbl)
      (puthash "sha256" (secure-hash 'sha256 (std-fs-read-bytes abs)) tbl)
      tbl)))

(defun test-macos-drag-resolve-app-bundle (target)
  "Return (APP EXECUTABLE DUMP) for bundle path or binary TARGET."
  (let* ((cand (directory-file-name (expand-file-name target)))
         (app (if (string-suffix-p ".app" cand) cand nil)))
    (while (and (null app) (not (member cand '("/" ""))))
      (setq cand (directory-file-name (file-name-directory cand)))
      (when (string-suffix-p ".app" cand)
        (setq app cand)))
    (unless (and app (file-directory-p app))
      (error "Expected a macOS .app bundle or executable: %s" target))
    (let ((exe (std-path-join (list app "Contents" "MacOS" "Femacs")))
          (dump (std-path-join (list app "Contents" "Resources" "libexec" "Femacs.pdmp"))))
      (unless (file-executable-p exe)
        (error "Missing bundle executable: %s" exe))
      (unless (file-regular-p dump)
        (error "Missing bundle dump: %s" dump))
      (list app exe dump))))

(defun test-macos-drag-read-callbacks (path)
  "Read bounded JSONL callback trace at PATH."
  (if (not (file-exists-p path))
      nil
    (let* ((attrs (file-attributes path))
           (size (and attrs (file-attribute-size attrs))))
      (when (and size (> size 1048576))
        (error "Native callback trace exceeds 1 MiB"))
      (let ((rows nil))
        (dolist (line (split-string (std-fs-read-string path) "\n" t))
          (let ((item (std-json-parse line)))
            (unless (hash-table-p item)
              (error "Callback trace line must be a JSON object"))
            (push item rows)))
        (nreverse rows)))))

(defun test-macos-drag-validate-motion-events (events &optional expected-title)
  "Validate ns-drag-motion-function EVENTS match EXPECTED-TITLE and ints."
  (let ((title (or expected-title test-macos-drag-target-title)))
    (and (listp events)
         (not (null events))
         (cl-every (lambda (row)
                     (and (hash-table-p row)
                          (eq (gethash "frame-live" row) t)
                          (equal (gethash "name" row) title)
                          (integerp (gethash "x" row))
                          (integerp (gethash "y" row))))
                   events))))

(defun test-macos-drag-validate-drag-receipt (ready-state motion-events callbacks expected-content expected-pid)
  "Return (OK . REASON) validating external Finder drag acceptance evidence."
  (cond
   ((not (hash-table-p ready-state))
    (cons nil "missing ready snapshot object"))
   ((or (not (eql (gethash "pid" ready-state) expected-pid))
        (not (equal (gethash "native" ready-state) "ns")))
    (cons nil "launched editor PID or window-system mismatch"))
   ((not (equal (gethash "frame" ready-state) test-macos-drag-target-title))
    (cons nil "unexpected target frame title in ready snapshot"))
   ((not (equal (gethash "opened" ready-state) expected-content))
    (cons nil "dropped file content was not opened with exact UTF-8 bytes"))
   ((not (test-macos-drag-validate-motion-events motion-events test-macos-drag-target-title))
    (cons nil "ns-drag-motion-function did not record live frame and ints"))
   (t
    (let ((ev-names (mapcar (lambda (r) (gethash "event" r)) callbacks)))
      (if (and (member "draggingUpdated" ev-names)
               (member "performDragOperation" ev-names))
          (cons t nil)
        (cons nil "native callback trace lacks draggingUpdated/performDragOperation"))))))

(provide 'test-macos-drag)
;;; test-macos-drag.el ends here
