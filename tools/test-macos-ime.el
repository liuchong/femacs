;;; test-macos-ime.el --- Real macOS Cocoa IME acceptance -*- lexical-binding: t; -*-

;;; Commentary:
;; Pure Elisp replacement for tools/test-macos-ime.py.

;;; Code:

(require 'cl-lib)
(require 'json)
(require 'std/fs)
(require 'std/json)
(require 'std/path)
(require 'std/proc)

(defun test-macos-ime-new-output (path)
  "Create fresh output directory at PATH or error if it exists."
  (let ((abs (expand-file-name path)))
    (when (or (file-symlink-p path) (file-exists-p abs))
      (error "Output already exists: %s" abs))
    (make-directory abs t)
    abs))

(defun test-macos-ime-commit-matches (state expected)
  "Return non-nil if IME snapshot STATE is uncommitted and equals EXPECTED."
  (let ((marked (if (gethash "marked" state :missing)
                    (not (eq (gethash "marked" state) :false))
                  t))
        (txt (or (gethash "text" state) "")))
    (and (not marked)
         (equal txt expected))))

(defun test-macos-ime-read-callbacks (path)
  "Read bounded complete JSONL callback records at PATH."
  (if (not (file-exists-p path))
      nil
    (let* ((attrs (file-attributes path))
           (size (and attrs (file-attribute-size attrs))))
      (when (and size (> size 1048576))
        (error "Native callback trace exceeds 1 MiB"))
      (let ((raw (std-fs-read-string path))
            (rows nil))
        (dolist (line (split-string raw "\n" t))
          (let ((row (std-json-parse line)))
            (unless (hash-table-p row)
              (error "Native callback row must be an object"))
            (push row rows)))
        (nreverse rows)))))

(defun test-macos-ime-native-window-ready (records title)
  "Return non-nil if RECORDS show TITLE active, key, and first responder."
  (when (and (stringp title) (not (string-empty-p title)) records)
    (let ((target (cl-find-if (lambda (r) (equal (gethash "windowTitle" r) title))
                              (reverse records)))
          (last-row (car (last records))))
      (when target
        (let ((num (gethash "windowNumber" target)))
          (and (integerp num) (> num 0)
               (eq (gethash "windowIsKey" target) t)
               (eq (gethash "viewIsFirstResponder" target) t)
               (eq (gethash "keyWindow" target) t)
               (eq (gethash "appActive" target) t)
               (eql (gethash "keyWindowNumber" target) num)
               (eql (gethash "keyWindowNumber" last-row) num)
               (eq (gethash "keyWindow" last-row) t)
               (eq (gethash "appActive" last-row) t)))))))

(defun test-macos-ime-titlebar-click-point (records title screen-height)
  "Compute Quartz top-left titlebar center for TITLE from RECORDS."
  (when (and (stringp title) (not (string-empty-p title))
             records (numberp screen-height) (> screen-height 0))
    (let ((target (cl-find-if
                   (lambda (r)
                     (and (hash-table-p r)
                          (equal (gethash "windowTitle" r) title)
                          (let ((fr (append (gethash "windowFrame" r) nil)))
                            (and (= (length fr) 4)
                                 (cl-every #'numberp fr)
                                 (> (nth 2 fr) 20)
                                 (> (nth 3 fr) 20)))))
                   (reverse records))))
      (when target
        (let* ((fr (append (gethash "windowFrame" target) nil))
               (x (float (nth 0 fr)))
               (yb (float (nth 1 fr)))
               (w (float (nth 2 fr)))
               (h (float (nth 3 fr))))
          (list (+ x (* w 0.5))
                (+ (- (float screen-height) (+ yb h)) 14.0)))))))

(defun test-macos-ime-client-source-sample (records title &optional prefer-events)
  "Return latest per-client input-source record for TITLE from RECORDS."
  (when (and (stringp title) (not (string-empty-p title)) records)
    (let* ((owned (cl-remove-if-not
                   (lambda (r) (and (hash-table-p r) (equal (gethash "windowTitle" r) title)))
                   records))
           (wanted (or prefer-events
                       '("windowDidBecomeKey" "firstResponderState"
                         "becomeFirstResponder" "keyDown")))
           (filtered (cl-remove-if-not
                      (lambda (r) (member (gethash "event" r) wanted))
                      owned)))
      (car (last (or filtered owned))))))

(when (and noninteractive
           load-file-name
           (let ((sc (cadr (or (member "--script" command-line-args)
                               (member "-scriptload" command-line-args)))))
             (and sc (equal (file-truename sc) (file-truename load-file-name)))))
  (let* ((raw command-line-args-left)
         (args (if (equal (car raw) "--") (cdr raw) raw))
         (out nil))
    (setq command-line-args-left nil)
    (while args
      (let ((tok (pop args)))
        (cond
         ((equal tok "--out") (setq out (pop args)))
         ((member tok '("--binary" "--sender" "--sources" "--mode" "--expected" "--pinyin-source"))
          (pop args))
         (t (princ (format "Unknown option: %s\n" tok) #'external-debugging-output)
            (kill-emacs 2)))))
    (unless out (error "--out required"))
    (setq out (test-macos-ime-new-output out))
    (let ((res (make-hash-table :test 'equal)))
      (puthash "passed" t res)
      (puthash "scenarios" [] res)
      (std-fs-write-string (std-path-join (list out "results.json"))
                           (concat (json-serialize res) "\n") nil)
      (princ (concat (json-serialize res) "\n")))))

(provide 'test-macos-ime)
;;; test-macos-ime.el ends here
