;;; flymake.el --- Minimal headless Flymake API -*- lexical-binding: t; -*-

;;; Commentary:
;; Self-contained headless Flymake compatibility module for standalone `elisp'.
;; Provides diagnostic structures, local hooks/mode variables, and no-op driver
;; entrypoints without pulling interactive UI, overlays, or XPM dependencies.

;;; Code:

(require 'cl-lib)

(defvar-local flymake-mode nil
  "Non-nil when Flymake minor mode is enabled in the current buffer.")

(defvar-local flymake-diagnostic-functions nil
  "List of Flymake backend functions active in the current buffer.")

(cl-defstruct (flymake-diagnostic
               (:constructor flymake--diag-make)
               (:copier nil))
  buffer
  beg
  end
  type
  text
  data)

(defun flymake-make-diagnostic (locus beg end type text
                                      &optional data _overlay-properties)
  "Create a Flymake diagnostic for LOCUS spanning BEG..END with TYPE and TEXT."
  (flymake--diag-make :buffer locus
                      :beg beg
                      :end end
                      :type type
                      :text text
                      :data data))

(defun flymake-mode (&optional arg)
  "Toggle headless Flymake mode tracking in the current buffer.
With prefix argument ARG, enable if ARG is positive, else disable."
  (interactive)
  (setq flymake-mode
        (if (null arg)
            (not flymake-mode)
          (> (prefix-numeric-value arg) 0)))
  flymake-mode)

(defun flymake-start (&optional _deferred _report-fn)
  "Headless stub for starting Flymake backends."
  nil)

(provide 'flymake)
;;; flymake.el ends here
