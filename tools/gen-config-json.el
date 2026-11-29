;;; gen-config-json.el --- Convert reference config.h to frozen JSON config -*- lexical-binding: t; -*-

;;; Commentary:
;; Pure Elisp replacement for tools/gen-config-json.py.

;;; Code:

(require 'cl-lib)
(require 'std/fs)
(require 'std/json)
(require 'std/path)

(defun gen-config-json--die (msg &rest args)
  "Print MSG formatted with ARGS to stderr and exit non-zero."
  (princ (concat (apply #'format msg args) "\n") #'external-debugging-output)
  (kill-emacs 1))

(defun gen-config-json--read-header (path)
  "Parse #define and /* #undef */ entries from C header PATH."
  (let ((defines (make-hash-table :test 'equal))
        (undefs nil)
        (out (make-hash-table :test 'equal))
        (case-fold-search nil))
    (dolist (raw-line (split-string (std-fs-read-string path) "\n"))
      (let ((line (string-trim raw-line)))
        (cond
         ((string-match "\\`/\\*[ \t]*#[ \t]*undef[ \t]+\\([A-Za-z_][A-Za-z0-9_]*\\)[ \t]*\\*/" line)
          (push (match-string 1 line) undefs))
         ((string-match "\\`#[ \t]*define[ \t]+\\([A-Za-z_][A-Za-z0-9_]*\\)\\(?:[ \t]+\\(.*\\)\\)?\\'" line)
          (let* ((name (match-string 1 line))
                 (val (string-trim (or (match-string 2 line) "1"))))
            (puthash name (if (string-empty-p val) "1" val) defines))))))
    (maphash (lambda (k v) (puthash k v out)) defines)
    (dolist (name (nreverse undefs))
      (unless (gethash name out)
        (puthash name "undefined" out)))
    out))

(defun gen-config-json--read-dump (path)
  "Parse clang -E -dM macro dump PATH keeping empty bodies."
  (let ((out (make-hash-table :test 'equal))
        (case-fold-search nil))
    (dolist (line (split-string (std-fs-read-string path) "\n"))
      (when (string-match "\\`#define[ \t]+\\([A-Za-z_][A-Za-z0-9_]*\\)\\(?:[ \t]+\\(.*\\)\\)?\\'" line)
        (puthash (match-string 1 line) (string-trim (or (match-string 2 line) "")) out)))
    out))

(defun gen-config-json--ordered-map (section order)
  "Build an alist from hash-table SECTION preserving ORDER then remaining keys."
  (let ((pairs nil)
        (seen (make-hash-table :test 'equal)))
    (dolist (name order)
      (let ((v (gethash name section)))
        (when v
          (puthash name t seen)
          (push (cons name v) pairs))))
    (maphash (lambda (k v)
               (unless (gethash k seen)
                 (push (cons k v) pairs)))
             section)
    (nreverse pairs)))

(defun gen-config-json--json-obj (alist)
  "Serialize ALIST of string->string pairs preserving exact key order."
  (concat "{"
          (mapconcat (lambda (kv)
                       (format "%s: %s" (std-json-stringify (car kv)) (std-json-stringify (cdr kv))))
                     alist ", ")
          "}"))

(defun gen-config-json--format-doc (target header-str macros-alist features-alist)
  "Format output config JSON document matching json.dumps(..., indent=2)."
  (let ((lines (nreverse
                (list "{"
                      (format "  \"target\": %s," (std-json-stringify target))
                      (format "  \"source\": %s," (std-json-stringify header-str))
                      "  \"macros\": {"))))
    (let ((n (length macros-alist)) (i 0))
      (dolist (kv macros-alist)
        (setq i (1+ i))
        (push (format "    %s: %s%s"
                      (std-json-stringify (car kv))
                      (std-json-stringify (cdr kv))
                      (if (< i n) "," ""))
              lines)))
    (if features-alist
        (progn
          (push "  }," lines)
          (push "  \"features\": {" lines)
          (let ((n (length features-alist)) (i 0))
            (dolist (kv features-alist)
              (setq i (1+ i))
              (push (format "    %s: %s%s"
                            (std-json-stringify (car kv))
                            (std-json-stringify (cdr kv))
                            (if (< i n) "," ""))
                    lines)))
          (push "  }" lines))
      (push "  }" lines))
    (push "}" lines)
    (ignore #'gen-config-json--json-obj)
    (concat (mapconcat #'identity (nreverse lines) "\n") "\n")))

(when (and noninteractive
           load-file-name
           (let ((sc (cadr (or (member "--script" command-line-args)
                               (member "-scriptload" command-line-args)))))
             (and sc (equal (file-truename sc) (file-truename load-file-name)))))
  (let* ((raw command-line-args-left)
         (args (if (equal (car raw) "--") (cdr raw) raw))
         (script-file (expand-file-name load-file-name))
         (repo (directory-file-name (file-name-directory (directory-file-name (file-name-directory script-file)))))
         (header-arg nil)
         (target "unnamed target")
         (keys-from (std-path-join (list repo "docs" "baseline" "config" "darwin-arm64.json")))
         (out-path nil)
         (macro-specs nil)
         (keys-from-header nil)
         (preprocessed nil)
         (order-from nil)
         (case-fold-search nil))
    (setq command-line-args-left nil)
    (while args
      (let ((tok (pop args)))
        (cond
         ((equal tok "--target") (setq target (pop args)))
         ((equal tok "--keys-from") (setq keys-from (pop args)))
         ((equal tok "--out") (setq out-path (pop args)))
         ((equal tok "--macro") (push (pop args) macro-specs))
         ((equal tok "--keys-from-header") (setq keys-from-header t))
         ((equal tok "--preprocessed") (setq preprocessed (pop args)))
         ((equal tok "--order-from") (setq order-from (pop args)))
         ((string-prefix-p "-" tok) (gen-config-json--die "unknown option: %s" tok))
         ((null header-arg) (setq header-arg tok))
         (t (gen-config-json--die "unexpected argument: %s" tok)))))
    (unless header-arg
      (gen-config-json--die "usage: gen-config-json.el HEADER [options]"))
    (setq macro-specs (nreverse macro-specs))
    (let ((header (gen-config-json--read-header header-arg))
          (corrected nil))
      (when preprocessed
        (let ((dump (gen-config-json--read-dump preprocessed))
              (hkeys nil))
          (maphash (lambda (k _v) (push k hkeys)) header)
          (dolist (name (nreverse hkeys))
            (let ((val (gethash name header)))
              (if (gethash name dump)
                  (let ((dval (gethash name dump)))
                    (puthash name (if (string-empty-p dval) val dval) header))
                (unless (equal val "undefined")
                  (push (cons name val) corrected)
                  (puthash name "undefined" header)))))))
      (when corrected
        (setq corrected (nreverse corrected))
        (princ (format "%d macro(s) the header spells but this configuration never defines (recorded as undefined):\n"
                       (length corrected)))
        (dolist (kv corrected)
          (princ (format "  %s: '%s' -> undefined\n" (car kv) (cdr kv)))))
      (let* ((keys-doc (std-json-parse (std-fs-read-string keys-from)))
             (other-macros (gethash "macros" keys-doc))
             (keys nil)
             (features (make-hash-table :test 'equal))
             (macros (make-hash-table :test 'equal)))
        (maphash (lambda (k _v) (push k keys)) other-macros)
        (setq keys (nreverse keys))
        (when keys-from-header
          (maphash (lambda (name value)
                     (when (and (string-match-p "\\`[A-Z_][A-Z0-9_]*\\'" name)
                                (not (gethash name other-macros))
                                (not (gethash name features)))
                       (puthash name value features)))
                   header))
        (dolist (k keys)
          (puthash k (or (gethash k header) "absent") macros))
        (dolist (spec macro-specs)
          (let ((eq-idx (string-search "=" spec)))
            (unless (and eq-idx (> eq-idx 0) (< (1+ eq-idx) (length spec)))
              (gen-config-json--die "--macro wants NAME=VALUE, not %s" spec))
            (let ((name (substring spec 0 eq-idx))
                  (val (substring spec (1+ eq-idx))))
              (if (gethash name macros)
                  (puthash name val macros)
                (setq keys (append keys (list name)))
                (puthash name val features)))))
        (let* ((ord-src (or order-from out-path))
               (order nil))
          (when (and ord-src (file-regular-p ord-src))
            (condition-case nil
                (let ((prev (std-json-parse (std-fs-read-string ord-src))))
                  (dolist (sec '("macros" "features"))
                    (let ((tbl (gethash sec prev)))
                      (when (hash-table-p tbl)
                        (maphash (lambda (k _v)
                                   (unless (member k order) (push k order)))
                                 tbl)))))
              (error nil)))
          (setq order (nreverse order))
          (let* ((m-alist (gen-config-json--ordered-map macros order))
                 (f-alist (when (> (hash-table-count features) 0)
                            (gen-config-json--ordered-map features order)))
                 (text (gen-config-json--format-doc target header-arg m-alist f-alist)))
            (if (null out-path)
                (princ text)
              (std-fs-mkdir-p (directory-file-name (file-name-directory (expand-file-name out-path))))
              (std-fs-write-string out-path text t)
              (let ((differing 0))
                (dolist (k keys)
                  (when (and (gethash k other-macros)
                             (not (equal (gethash k macros) (gethash k other-macros))))
                    (setq differing (1+ differing))))
                (princ (format "wrote %s (%d macro(s), %d differ from %s)\n"
                               out-path (hash-table-count macros) differing
                               (file-name-nondirectory keys-from)))))))))))

(provide 'gen-config-json)
;;; gen-config-json.el ends here
