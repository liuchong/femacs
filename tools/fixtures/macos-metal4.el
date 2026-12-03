;;; macos-metal4.el --- Live Metal 4, CoreText atlas, Liquid Glass, and IME workout -*- lexical-binding: t; -*-

(require 'json)

(setq inhibit-startup-screen t
      initial-scratch-message nil
      ring-bell-function #'ignore)

(defvar femacs-m4-report (getenv "FEMACS_METAL4_REPORT"))

(let ((buf (get-buffer-create "*femacs-metal4-acceptance*")))
  (switch-to-buffer buf)
  (emacs-lisp-mode)
  (when (fboundp 'font-lock-mode)
    (font-lock-mode 1))
  (let ((inhibit-read-only t))
    (erase-buffer)
    (dotimes (i 100000)
      (insert (format ";; %06d (defun fe-sample-%d (x) \"中文测试 日本語テスト 🚀✨\" (+ x %d))\n"
                      i i (mod i 97))))
    ;; Add wave undercurl and underline faces on visible lines at top.
    (goto-char (point-min))
    (let ((ov1 (make-overlay (point-min) (min (point-max) (+ (point-min) 40))))
          (ov2 (make-overlay (min (point-max) (+ (point-min) 45))
                             (min (point-max) (+ (point-min) 90)))))
      (overlay-put ov1 'face '(:underline (:style wave :color "#ff453a")))
      (overlay-put ov2 'face '(:underline t :foreground "#64d2ff"))))
  (goto-char (point-min))
  (set-buffer-modified-p nil)

  ;; Drive Chrome/Liquid Glass overlay updates, tab-bar toggle, and theme contrast.
  (modify-frame-parameters nil '((name . "FEmacs Metal 4 Live") (width . 100) (height . 36)))
  (when (fboundp 'tab-bar-mode)
    (tab-bar-mode 1))
  (message "Liquid Glass Echo Telemetry Check — 中文 日本語 🚀")
  (redisplay t)
  (sit-for 0.05)

  ;; Exercise high-speed scrolling across 100k lines so GPU scroll + atlas rasterizer run >= 30 frames.
  (dotimes (step 30)
    (forward-line (if (< step 15) 600 -450))
    (recenter)
    (message "Frame step %d / 30 at line %d" (1+ step) (line-number-at-pos))
    (redisplay t)
    (sit-for 0.015))

  ;; Exercise resize geometry updates and dark/light appearance theme switch.
  (set-background-color "#1c1c1e")
  (set-foreground-color "#f2f2f7")
  (set-frame-size (selected-frame) 116 42)
  (redisplay t)
  (sit-for 0.03)
  (set-background-color "#ffffff")
  (set-foreground-color "#1d1d1f")
  (set-frame-size (selected-frame) 88 30)
  (redisplay t)
  (sit-for 0.03)

  ;; Exercise IME working-text / cursor rect path in Lisp without blocking.
  (goto-char (point-min))
  (forward-line 4)
  (forward-char 12)
  (redisplay t)
  (sit-for 0.02)
  (when (fboundp 'ns-insert-working-text)
    (ignore-errors
      (ns-insert-working-text "nihao" 5)))
  (redisplay t)
  (sit-for 0.03)
  (when (fboundp 'ns-delete-working-text)
    (ignore-errors
      (ns-delete-working-text)))
  (redisplay t)
  (sit-for 0.05)

  (when (and femacs-m4-report (not (string-empty-p femacs-m4-report)))
    (let ((summary
           `((pid . ,(emacs-pid))
             (window_system . ,(if window-system (symbol-name window-system) "nil"))
             (line_count . ,(count-lines (point-min) (point-max)))
             (buffer_bytes . ,(buffer-size))
             (frame_pixel_size . ,(vector (frame-pixel-width) (frame-pixel-height)))
             (tab_bar_lines . ,(or (frame-parameter nil 'tab-bar-lines) 0))
             (frame_name . ,(or (frame-parameter nil 'name) ""))
             (features_ns . ,(if (featurep 'ns-win) t :json-false)))))
      (with-temp-file femacs-m4-report
        (insert (json-encode summary) "\n"))))

  (kill-emacs 0))
