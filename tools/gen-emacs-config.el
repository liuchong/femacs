;;; gen-emacs-config.el --- Generate Android EmacsConfig.kt shared-library list -*- lexical-binding: t; -*-

;;; Commentary:
;; Pure Elisp replacement for tools/gen-emacs-config.py.

;;; Code:

(require 'cl-lib)
(require 'std/fs)
(require 'std/path)
(require 'std/proc)

(defconst gen-emacs-config--header
  "// femacs: generated from emacs/java/Makefile.in 409-427 (fd7afced403).
// This is a generated file.  Do not edit!

package org.femacs

object EmacsConfig {
  /* The reference's `public static final String[] EMACS_SHARED_LIBRARIES`, the list
     `EmacsNative`'s static initialiser loads through `System.loadLibrary`.  Its recipe is
     `java/Makefile.in` 375-404: the `(NEEDED)` closure of the linked library, each entry
     `$(basename $(notdir ...))` - a library *name* with no `.so` suffix.  */
  @JvmField
  val EMACS_SHARED_LIBRARIES: Array<String> = arrayOf({libraries})
}
")

(defconst gen-emacs-config--system-libs '("z" "c" "m" "dl" "log" "android"))

(defun gen-emacs-config--die (msg &rest args)
  "Print MSG formatted with ARGS to stderr and exit non-zero."
  (princ (concat (apply #'format msg args) "\n") #'external-debugging-output)
  (kill-emacs 1))

(defun gen-emacs-config--find-readelf (explicit)
  "Locate llvm-readelf from EXPLICIT or Android NDK/SDK environment."
  (if explicit
      explicit
    (let ((found nil))
      (dolist (env '("ANDROID_NDK_HOME" "ANDROID_NDK_ROOT"))
        (unless found
          (let ((root (getenv env)))
            (when (and root (not (string-empty-p root)) (file-directory-p root))
              (let ((cands (sort (std-fs-glob root "toolchains/llvm/prebuilt/*/bin/llvm-readelf") #'string<)))
                (when cands (setq found (car (last cands)))))))))
      (unless found
        (let* ((home (or (getenv "ANDROID_SDK_ROOT") (getenv "ANDROID_HOME")))
               (sdk (if (and home (not (string-empty-p home)))
                        home
                      (expand-file-name "~/Library/Android/sdk"))))
          (when (file-directory-p sdk)
            (let ((cands (sort (std-fs-glob sdk "ndk/*/toolchains/llvm/prebuilt/*/bin/llvm-readelf") #'string<)))
              (when cands (setq found (car (last cands))))))))
      found)))

(defun gen-emacs-config--needed (readelf lib-path)
  "Run READELF -d on LIB-PATH returning list of DT_NEEDED library basenames."
  (let* ((res (std-proc-run readelf (list "-d" lib-path)))
         (code (or (gethash "code" res) 127))
         (stdout (or (gethash "stdout" res) ""))
         (stderr (or (gethash "stderr" res) "")))
    (when (/= code 0)
      (let ((msg (string-trim (if (string-empty-p stderr) stdout stderr))))
        (gen-emacs-config--die "%s could not read %s: %s"
                               readelf lib-path (substring msg 0 (min 200 (length msg))))))
    (let ((out nil)
          (pos 0)
          (case-fold-search nil))
      (while (string-match "(NEEDED)[ \t]+Shared library: \\[\\([^]]+\\)\\]" stdout pos)
        (push (match-string 1 stdout) out)
        (setq pos (match-end 0)))
      (nreverse out))))

(defun gen-emacs-config--dependency-closure (readelf lib-path)
  "Compute topological DT_NEEDED closure for LIB-PATH using READELF."
  (let ((order nil)
        (seen (make-hash-table :test 'equal)))
    (cl-labels ((visit (p)
                  (let ((key (expand-file-name p)))
                    (unless (gethash key seen)
                      (puthash key t seen)
                      (let ((dir (directory-file-name (file-name-directory key))))
                        (dolist (entry (gen-emacs-config--needed readelf key))
                          (let ((sibling (std-path-join (list dir entry))))
                            (when (file-regular-p sibling)
                              (visit sibling)))
                          (let ((name (if (string-suffix-p ".so" entry) (substring entry 0 -3) entry)))
                            (unless (member name order)
                              (push name order)))))))))
      (visit lib-path))
    (nreverse order)))

(when (and noninteractive
           load-file-name
           (let ((sc (cadr (or (member "--script" command-line-args)
                               (member "-scriptload" command-line-args)))))
             (and sc (equal (file-truename sc) (file-truename load-file-name)))))
  (let* ((raw command-line-args-left)
         (args (if (equal (car raw) "--") (cdr raw) raw))
         (out-dir nil)
         (library nil)
         (readelf-arg nil))
    (setq command-line-args-left nil)
    (while args
      (let ((tok (pop args)))
        (cond
         ((equal tok "--out") (setq out-dir (pop args)))
         ((equal tok "--library") (setq library (pop args)))
         ((equal tok "--readelf") (setq readelf-arg (pop args)))
         (t (gen-emacs-config--die "unknown option: %s" tok)))))
    (let ((libs nil))
      (when library
        (unless (file-regular-p library)
          (gen-emacs-config--die "--library %s does not exist (build it, or leave the flag off)" library))
        (let ((relf (gen-emacs-config--find-readelf readelf-arg)))
          (unless relf
            (gen-emacs-config--die "no llvm-readelf found: pass --readelf, or set ANDROID_NDK_HOME / ANDROID_SDK_ROOT"))
          (setq libs (gen-emacs-config--dependency-closure relf library))))
      (let* ((joined (mapconcat (lambda (n) (format "\"%s\"" n)) libs ", "))
             (text (replace-regexp-in-string "{libraries}" joined gen-emacs-config--header t t)))
        (if (null out-dir)
            (princ text)
          (std-fs-mkdir-p out-dir)
          (let ((dest (std-path-join (list out-dir "EmacsConfig.kt"))))
            (std-fs-write-string dest text t)
            (let ((loaded (cl-remove-if
                           (lambda (n)
                             (member (if (string-prefix-p "lib" n) (substring n 3) n)
                                     gen-emacs-config--system-libs))
                           libs))
                  (detail (if library
                              (format "%d (NEEDED) entr%s of %s"
                                      (length libs) (if (= (length libs) 1) "y" "ies") library)
                            "no library named")))
              (princ (format "wrote %s (%s)\n" dest detail))
              (when library
                (princ (format "EmacsConfig: loads at startup: %s (the APK must carry every one of those)\n"
                               (if loaded (mapconcat #'identity loaded " ") "none")))))))))))

(provide 'gen-emacs-config)
;;; gen-emacs-config.el ends here
