;;; probe-inputs.el --- Generate JNI audit inputs from NDK and owned mirror -*- lexical-binding: t; -*-

;;; Commentary:
;; Pure Elisp replacement for tools/probe-inputs.py.

;;; Code:

(require 'std/fs)
(require 'std/json)
(require 'std/path)

(defun probe-inputs-jni (header mirror out)
  "Generate verify.c and rust-jni.rs in OUT from HEADER and MIRROR."
  (let* ((lines (split-string (std-fs-read-string header) "\n"))
         (start (let ((idx 0) (found nil))
                  (dolist (l lines)
                    (when (and (not found) (string-prefix-p "struct JNINativeInterface" l))
                      (setq found idx))
                    (setq idx (1+ idx)))
                  (unless found (error "Missing struct JNINativeInterface in %s" header))
                  found))
         (end (let ((idx (1+ start)) (found nil))
                (while (and (< idx (length lines)) (not found))
                  (when (string-prefix-p "};" (nth idx lines))
                    (setq found idx))
                  (setq idx (1+ idx)))
                (unless found (error "Unterminated struct JNINativeInterface in %s" header))
                found))
         (body-raw (mapconcat #'identity (cl-subseq lines (1+ start) end) "\n"))
         (body (replace-regexp-in-string "/\\*[^*]*\\*+\\([^/*][^*]*\\*+\\)*/" " " body-raw t nil))
         (case-fold-search nil)
         (names nil))
    (dolist (decl (split-string body ";"))
      (let ((txt (string-trim (replace-regexp-in-string "[ \t\n\r]+" " " decl t t))))
        (unless (string-empty-p txt)
          (cond
           ((string-match "\\`[A-Za-z_][A-Za-z0-9_ ]*\\**[ \t]*([ \t]*\\*[ \t]*\\([A-Za-z_][A-Za-z0-9_]*\\)[ \t]*)" txt)
            (push (match-string 1 txt) names))
           ((string-match "\\`void[ \t]*\\*[ \t]*\\(reserved[0-9]+\\)\\'" txt)
            (push (match-string 1 txt) names))
           (t (error "Unparsed JNI header field: %s" txt))))))
    (setq names (nreverse names))
    (let* ((rust (std-fs-read-string mirror))
           (bstart (string-search "pub struct JNINativeInterface" rust))
           (tail (if bstart (substring rust bstart) (error "Missing mirror JNINativeInterface")))
           (bend (string-search "\n}" tail))
           (block (if bend (substring tail 0 bend) (error "Unterminated mirror JNINativeInterface")))
           (fields nil)
           (pos 0))
      (while (string-match "^  pub \\([A-Za-z_][A-Za-z0-9_]*\\):" block pos)
        (push (match-string 1 block) fields)
        (setq pos (match-end 0)))
      (setq fields (nreverse fields))
      (unless (and names (equal names fields))
        (error "NDK and mirror JNI field membership/order differ"))
      (let ((c-lines (list "#include <stddef.h>" "#include <jni.h>"))
            (i 0))
        (dolist (name names)
          (push (format "_Static_assert(offsetof(struct JNINativeInterface, %s) == %d, \"%s\");" name (* 8 i) name) c-lines)
          (setq i (1+ i)))
        (push (format "_Static_assert(sizeof(struct JNINativeInterface) == %d, \"size\");" (* 8 (length names))) c-lines)
        (push "int main(void) { return 0; }" c-lines)
        (let ((verify-c (std-path-join (list out "verify.c")))
              (rust-rs (std-path-join (list out "rust-jni.rs"))))
          (when (or (file-exists-p verify-c) (file-exists-p rust-rs))
            (error "Destination probe files already exist under %s" out))
          (std-fs-write-string verify-c (concat (mapconcat #'identity (nreverse c-lines) "\n") "\n"))
          (std-fs-write-string
           rust-rs
           (concat
            "#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code, unused_imports, unused_macros, unused_variables)]\n"
            "use std::ffi::{c_char,c_int,c_void};\n"
            (format "include!(%s);\n" (std-json-stringify (file-truename (expand-file-name mirror))))
            "fn main() {}\n"))
          (princ (format "JNI ordered entries: %d; C offset assertions: %d\n"
                         (length names) (1+ (length names)))))))))

(when (and noninteractive
           load-file-name
           (let ((sc (cadr (or (member "--script" command-line-args)
                               (member "-scriptload" command-line-args)))))
             (and sc (equal (file-truename sc) (file-truename load-file-name)))))
  (let* ((raw command-line-args-left)
         (args (if (equal (car raw) "--") (cdr raw) raw)))
    (setq command-line-args-left nil)
    (unless (and (= (length args) 4) (equal (nth 0 args) "jni"))
      (princ "usage: probe-inputs.el jni HEADER MIRROR OWNED_OUT\n" #'external-debugging-output)
      (kill-emacs 1))
    (probe-inputs-jni (nth 1 args) (nth 2 args) (nth 3 args))))

(provide 'probe-inputs)
;;; probe-inputs.el ends here
