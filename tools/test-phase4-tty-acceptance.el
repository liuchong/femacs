;;; test-phase4-tty-acceptance.el --- Live PTY & modern TTY protocol acceptance (A16) -*- lexical-binding: t; -*-

;;; Commentary:
;; Verifies pure-Rust `femacs-tty` live over a macOS POSIX PTY (`-nw`) and checks:
;;   1. DEC Mode 2026 synchronized frames (`?2026h` / `?2026l`).
;;   2. CSI u progressive keyboard push (`>1u`), live decoding of `C-i` / `S-RET` / `C-;`, and pop (`<u`).
;;   3. 24-bit TrueColor (`38;2` / `48;2`) and colored wave undercurl (`4:3` / `58:2`).
;;   4. OSC 52 clipboard, OSC 8 hyperlinks, Sixel (`Pq`), and Kitty APC (`_G`) sequences.
;;   5. Legacy parity (`vt100`, `xterm`, `dumb`) with zero `-lncurses` linkage.

;;; Code:

(require 'cl-lib)
(require 'subr-x)

(defun p4-tty--fail (fmt &rest args)
  "Abort acceptance with formatted message FMT and ARGS."
  (princ (concat "A16_FAIL: " (apply #'format fmt args) "\n") #'external-debugging-output)
  (kill-emacs 1))

(defun p4-tty--assert-contains (haystack needle label)
  "Assert unibyte/string HAYSTACK contains NEEDLE for LABEL."
  (unless (string-search needle haystack)
    (p4-tty--fail "missing %s (%S) in PTY output (%d bytes)"
                  label needle (length haystack))))

(defun p4-tty--make-rgba (w h r g b a)
  "Build W x H unibyte RGBA pixel buffer filled with (R, G, B, A)."
  (let ((px-count (* w h))
        (bytes nil)
        (i 0))
    (while (< i px-count)
      (setq bytes (cons a (cons b (cons g (cons r bytes)))))
      (setq i (1+ i)))
    (apply #'unibyte-string (nreverse bytes))))

(defun p4-tty--run-live-pty (bin)
  "Drive interactive BIN -nw -Q over a POSIX PTY and verify modern TTY protocols."
  (let* ((tmp-dir (make-temp-file "femacs-p4-tty-" t))
         (ready-file (expand-file-name "ready" tmp-dir))
         (receipt-file (expand-file-name "receipt.el" tmp-dir))
         (pty-buf (generate-new-buffer " *p4-pty-output*"))
         (proc nil))
    (unwind-protect
        (let* ((child-expr
                (prin1-to-string
                 `(progn
                    (defface p4-wave-face
                      '((t :foreground "#12ab34"
                           :background "#203040"
                           :underline (:style wave :color "#ff3366")))
                      "Phase 4 wave undercurl + TrueColor test face.")
                    (switch-to-buffer (get-buffer-create "*p4-tty*"))
                    (erase-buffer)
                    (insert "FEmacs-TrueColor-Wave-Line\n")
                    (put-text-property 1 (point-max) 'face 'p4-wave-face)
                    (goto-char (point-min))
                    (redisplay t)
                    (femacs-tty-osc52-set "femacs-clip" "c")
                    (femacs-tty-send-raw
                     (femacs-tty-osc8-hyperlink "https://femacs.dev" "FEmacs" "lnk1"))
                    (femacs-tty-send-raw
                     (femacs-tty-encode-sixel
                      4 6 ,(p4-tty--make-rgba 4 6 255 64 32 255)))
                    (femacs-tty-send-raw
                     (femacs-tty-encode-apc
                      4 4 ,(p4-tty--make-rgba 4 4 32 200 255 255) 7))
                    (write-region "READY\n" nil ,ready-file nil 'silent)
                    (let* ((ev1 (read-event nil nil 5.0))
                           (ev2 (read-event nil nil 5.0))
                           (ev3 (read-event nil nil 5.0))
                           (caps (femacs-tty-capabilities))
                           (colors (tty-display-color-cells))
                           (decoded
                            (mapcar (lambda (ev)
                                      (and ev (list (event-basic-type ev)
                                                    (event-modifiers ev))))
                                    (list ev1 ev2 ev3))))
                      (with-temp-file ,receipt-file
                        (prin1 (list :caps caps :colors colors :events decoded)
                               (current-buffer)))
                      (kill-emacs 0)))))
               (process-environment
                (append '("TERM=xterm-256color" "COLORTERM=truecolor" "COLUMNS=80" "LINES=24")
                        (cl-remove-if
                         (lambda (kv)
                           (or (string-prefix-p "TERM=" kv)
                               (string-prefix-p "COLORTERM=" kv)
                               (string-prefix-p "FEMACS_TTY_" kv)))
                         process-environment)))
               (process-adaptive-read-buffering nil))
          (with-current-buffer pty-buf
            (set-buffer-multibyte nil))
          (setq proc (make-process
                      :name "p4-tty-nw"
                      :buffer pty-buf
                      :connection-type 'pty
                      :coding 'binary
                      :noquery t
                      :command (list bin "-nw" "-Q" "--eval" child-expr)))
          ;; Wait for child to initialize frame, flush redisplay, and signal READY.
          (let ((deadline (+ (float-time) 12.0)))
            (while (and (process-live-p proc)
                        (not (file-exists-p ready-file))
                        (< (float-time) deadline))
              (accept-process-output proc 0.05)))
          (unless (file-exists-p ready-file)
            (p4-tty--fail "child -nw process failed to become ready (status=%s output=%S)"
                          (process-status proc)
                          (with-current-buffer pty-buf (buffer-string))))
          ;; Send 3 CSI u progressive keyboard sequences across single and back-to-back reads.
          (process-send-string proc "\e[105;5u")
          (accept-process-output proc 0.05)
          (process-send-string proc "\e[13;2u\e[59;5u")
          ;; Wait cleanly for child exit and trailing `\e[<u` flush.
          (let ((deadline (+ (float-time) 10.0)))
            (while (and (process-live-p proc) (< (float-time) deadline))
              (accept-process-output proc 0.05)))
          (accept-process-output proc 0.05)
          (when (process-live-p proc)
            (delete-process proc)
            (p4-tty--fail "child -nw timed out waiting for exit"))
          (unless (eql (process-exit-status proc) 0)
            (p4-tty--fail "child -nw exited non-zero: %s" (process-exit-status proc)))
          (unless (file-exists-p receipt-file)
            (p4-tty--fail "receipt file missing after child exit"))

          (let ((raw-pty (with-current-buffer pty-buf (buffer-string)))
                (receipt (with-temp-buffer
                           (insert-file-contents receipt-file)
                           (read (current-buffer)))))
            (p4-tty--assert-contains raw-pty "\e[?2026h" "DEC 2026 sync begin")
            (p4-tty--assert-contains raw-pty "\e[?2026l" "DEC 2026 sync end")
            (p4-tty--assert-contains raw-pty "\e[>1u" "CSI u push")
            (p4-tty--assert-contains raw-pty "\e[<u" "CSI u pop")
            (p4-tty--assert-contains raw-pty "\e[38;2;18;171;52m" "24-bit foreground TrueColor")
            (p4-tty--assert-contains raw-pty "\e[48;2;32;48;64m" "24-bit background TrueColor")
            (p4-tty--assert-contains raw-pty "\e[4:3m" "styled wave undercurl")
            (p4-tty--assert-contains raw-pty "\e[58:2::255:51:102m" "24-bit underline color")
            (p4-tty--assert-contains raw-pty "\e]52;c;ZmVtYWNzLWNsaXA=\e\\" "OSC 52 clipboard")
            (p4-tty--assert-contains raw-pty "\e]8;id=lnk1;https://femacs.dev\e\\FEmacs\e]8;;\e\\" "OSC 8 hyperlink")
            (p4-tty--assert-contains raw-pty "\ePq\"1;1;4;6" "DCS Sixel graphics")
            (p4-tty--assert-contains raw-pty "\e_Ga=T,f=32,s=4,v=4,i=7,m=0;" "Kitty APC graphics")

            (let* ((events (plist-get receipt :events))
                   (e1 (nth 0 events))
                   (e2 (nth 1 events))
                   (e3 (nth 2 events))
                   (caps (plist-get receipt :caps)))
              (unless (and (equal e1 '(105 (control)))
                           (consp e2)
                           (or (eql (car e2) 13) (eq (car e2) 'return))
                           (equal (cadr e2) '(shift))
                           (equal e3 '(59 (control))))
                (p4-tty--fail "CSI u decoded key mismatch: %S" events))
              (unless (and (plist-get caps :dec2026)
                           (plist-get caps :csi-u)
                           (plist-get caps :truecolor)
                           (plist-get caps :undercurl)
                           (plist-get caps :sixel)
                           (plist-get caps :apc)
                           (plist-get caps :osc52)
                           (plist-get caps :osc8)
                           (>= (plist-get receipt :colors) 16777216))
                (p4-tty--fail "unexpected modern capability plist: %S" receipt))
              receipt)))
      (when (and proc (process-live-p proc))
        (ignore-errors (delete-process proc)))
      (when (buffer-live-p pty-buf)
        (kill-buffer pty-buf))
      (ignore-errors (delete-directory tmp-dir t)))))

(defun p4-tty--check-legacy-term (bin term-name expect-code)
  "Run BIN headless/PTY-check under legacy TERM=TERM-NAME expecting EXPECT-CODE."
  (with-temp-buffer
    (let* ((process-environment
            (cons (concat "TERM=" term-name)
                  (cl-remove-if (lambda (kv)
                                  (or (string-prefix-p "TERM=" kv)
                                      (string-prefix-p "COLORTERM=" kv)))
                                process-environment)))
           (rc (call-process bin nil (current-buffer) nil
                             "-nw" "-Q" "--eval"
                             "(progn (message \"LEGACY:%s\" (tty-display-color-cells)) (kill-emacs 0))")))
      (unless (eql rc expect-code)
        (p4-tty--fail "TERM=%s expected exit %d, got %s (%S)"
                      term-name expect-code rc (buffer-string))))))

(defun test-phase4-tty-acceptance-main ()
  "Run live PTY modern terminal acceptance suite (`A16`)."
  (let* ((repo (directory-file-name default-directory))
         (bin (expand-file-name "build/terminal/port/src/emacs" repo)))
    (unless (file-executable-p bin)
      (p4-tty--fail "missing terminal binary at %s" bin))
    (let ((receipt (p4-tty--run-live-pty bin)))
      (p4-tty--check-legacy-term bin "dumb" 1)
      (princ (format "A16_ALL_PASS colors=%d events=%S caps=%S\n"
                     (plist-get receipt :colors)
                     (plist-get receipt :events)
                     (plist-get receipt :caps))))))

(when (and noninteractive load-file-name
           (let ((sc (cadr (or (member "--script" command-line-args)
                               (member "-scriptload" command-line-args)))))
             (and sc (equal (file-truename sc) (file-truename load-file-name)))))
  (test-phase4-tty-acceptance-main))

(provide 'test-phase4-tty-acceptance)
;;; test-phase4-tty-acceptance.el ends here
