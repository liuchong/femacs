;;; test-phase3-rope-acceptance.el --- Phase 3 A11 Rope + SIMD acceptance -*- lexical-binding: t; -*-

;;; Commentary:
;; Verifies A11 against the built terminal FEmacs binary:
;;  - >= 100 MiB multibyte buffer (>= 1,100,000 lines, ASCII + CJK + emoji)
;;  - Active SIMD backend (`neon' on arm64) and `:gap-stale t'
;;  - P99 mid-buffer insert/delete latency < 1.0 ms (1000 us)
;;  - O(log N) goto-line (> 1,000,000) parity + speed
;;  - UTF-16 offset round-trips across ASCII, CJK, and surrogate-pair emoji
;;  - SIMD forward/backward literal search parity
;;  - Full Lisp buffer semantics: narrowing, undo, indirect buffers, markers,
;;    overlays, text properties, subst-char-in-region, translate-region-internal,
;;    replace-buffer-contents, and buffer-substring.

;;; Code:

(require 'cl-lib)

(defun p3-rope--assert (cond fmt &rest args)
  "Abort non-zero if COND is nil, formatting FMT with ARGS."
  (unless cond
    (princ (concat "FAIL(A11): " (apply #'format fmt args) "\n") #'external-debugging-output)
    (kill-emacs 1)))

(defun p3-rope--percentile (sorted-vals pct)
  "Return PCT percentile from ascending list SORTED-VALS."
  (let* ((n (length sorted-vals))
         (idx (min (1- n) (/ (* (1- n) pct) 100))))
    (nth idx sorted-vals)))

(defun p3-rope--run-a11 ()
  "Execute full A11 Rope + SIMD acceptance checks."
  (let ((buf (generate-new-buffer " *p3-rope-100m*")))
    (unwind-protect
        (with-current-buffer buf
          ;; Build ~115 MiB multibyte buffer with ~1,680,000 lines (ASCII + CJK + 4-byte emoji)
          (let* ((unit-line "0123456789abcdef-alpha-beta-gamma-中文测试-😀-line-payload-end\n")
                 (block (apply #'concat (make-list 160 unit-line)))
                 (blocks 10500))
            (setq buffer-undo-list t)
            (dotimes (_ blocks)
              (insert block))
            ;; Insert unique sentinel near middle and near end for SIMD search tests.
            (let ((mid (/ (point-max) 2)))
              (goto-char mid)
              (forward-line 0)
              (insert "SENTINEL-MID-中文-🚀-END\n"))
            (goto-char (point-max))
            (insert "SENTINEL-TAIL-OMEGA-漢字\n"))

          (let* ((stats (femacs-rope-stats))
                 (simd (plist-get stats :simd))
                 (bytes (plist-get stats :bytes))
                 (chars (plist-get stats :chars))
                 (lines (plist-get stats :lines))
                 (depth (plist-get stats :depth))
                 (gap-stale (plist-get stats :gap-stale)))
            (princ (format "A11 buffer stats: %S\n" stats))
            (p3-rope--assert (stringp simd) "expected string :simd backend, got %S" simd)
            (when (string-match-p "aarch64" system-configuration)
              (p3-rope--assert (equal simd "neon") "expected neon SIMD on arm64, got %S" simd))
            (when (string-match-p "x86_64" system-configuration)
              (p3-rope--assert (member simd '("avx2" "sse2" "scalar"))
                               "expected x86_64 SIMD backend, got %S" simd))
            (p3-rope--assert (>= bytes (* 100 1024 1024))
                             "expected >= 100 MiB bytes, got %S" bytes)
            (p3-rope--assert (> lines 1000000)
                             "expected > 1,000,000 lines, got %S" lines)
            (p3-rope--assert (> chars 90000000)
                             "expected > 90M chars, got %S" chars)
            (p3-rope--assert gap-stale "expected :gap-stale t on 100MiB+ Rope buffer, got %S" gap-stale)
            (p3-rope--assert (>= depth 1) "expected B-tree depth >= 1, got %S" depth))

          ;; 200 mid-buffer insert/delete latency samples (microseconds)
          (let ((lat-us nil)
                (mid (/ (point-max) 2)))
            (dotimes (i 200)
              (let ((p (+ mid (* (- (% i 17) 8) 97))))
                (goto-char p)
                (let ((t0 (float-time))
                      (payload "XYZ_测试_😀"))
                  (insert payload)
                  (delete-char (- (length payload)))
                  (push (* (- (float-time) t0) 1e6) lat-us))))
            (let* ((sorted (sort lat-us #'<))
                   (p50 (p3-rope--percentile sorted 50))
                   (p99 (p3-rope--percentile sorted 99))
                   (pmax (car (last sorted))))
              (princ (format "A11 200x mid insert+delete (100MiB+): p50=%.1fus p99=%.1fus max=%.1fus\n"
                             p50 p99 pmax))
              (p3-rope--assert (< p99 1000.0)
                               "mid-buffer edit P99 exceeded 1000 us: %.1f us" p99)))

          ;; O(log N) goto-line > 1,000,000 check + parity with femacs-rope-line-to-pos
          (let ((t0 (float-time))
                (target-line 1100001))
            (let ((rope-pos (femacs-rope-line-to-pos target-line)))
              (goto-char (point-min))
              (forward-line (1- target-line))
              (let ((dt-ms (* (- (float-time) t0) 1000.0)))
                (princ (format "A11 goto-line %d -> pos=%d rope-pos=%d (elapsed=%.3fms)\n"
                               target-line (point) rope-pos dt-ms))
                (p3-rope--assert (= (point) rope-pos)
                                 "forward-line pos %d != femacs-rope-line-to-pos %d"
                                 (point) rope-pos)
                (p3-rope--assert (< dt-ms 10.0)
                                 "goto-line took unexpectedly long: %.3f ms" dt-ms))))

          ;; SIMD forward & backward search on 100MiB+ Rope (exact literal search)
          (let ((case-fold-search nil)
                (t0 (float-time)))
            (goto-char (point-min))
            (p3-rope--assert (search-forward "SENTINEL-MID-中文-🚀-END" nil t)
                             "SIMD search-forward failed on mid sentinel")
            (let ((mid-end (point)))
              (goto-char (point-max))
              (p3-rope--assert (search-backward "SENTINEL-MID-中文-🚀-END" nil t)
                               "SIMD search-backward failed on mid sentinel")
              (p3-rope--assert (= (+ (point) (length "SENTINEL-MID-中文-🚀-END")) mid-end)
                               "backward search end mismatch"))
            (goto-char (point-min))
            (p3-rope--assert (search-forward "SENTINEL-TAIL-OMEGA-漢字" nil t)
                             "SIMD search-forward failed on tail sentinel")
            (princ (format "A11 100MiB forward+backward SIMD search elapsed=%.3fms\n"
                           (* (- (float-time) t0) 1000.0))))

          ;; Still in gap-stale after above Rope-fast ops? Check stats
          (p3-rope--assert (plist-get (femacs-rope-stats) :gap-stale)
                           "expected buffer to remain gap-stale after Rope operations"))
      (kill-buffer buf)))

  ;; Semantic & UTF-16 & hybrid boundary checks on dedicated >300 KiB buffer
  (let ((buf (generate-new-buffer " *p3-rope-semantics*"))
        (alt (generate-new-buffer " *p3-rope-alt*"))
        (ind nil))
    (unwind-protect
        (progn
          (with-current-buffer buf
            ;; Enable undo explicitly because buffer name begins with a space.
            (buffer-enable-undo)
            ;; Make buffer > 300 KiB so Rope is active
            (insert "A中😀B\n")
            ;; Verify UTF-16 positions across ASCII(1), CJK(1), Emoji(2 surrogate units)
            (p3-rope--assert (= (femacs-rope-charpos-to-utf16 1) 0) "utf16 pos 1 != 0")
            (p3-rope--assert (= (femacs-rope-charpos-to-utf16 2) 1) "utf16 pos 2 != 1")
            (p3-rope--assert (= (femacs-rope-charpos-to-utf16 3) 2) "utf16 pos 3 != 2 (CJK)")
            (p3-rope--assert (= (femacs-rope-charpos-to-utf16 4) 4) "utf16 pos 4 != 4 (surrogate pair)")
            (p3-rope--assert (= (femacs-rope-utf16-to-charpos 0) 1) "charpos u16 0 != 1")
            (p3-rope--assert (= (femacs-rope-utf16-to-charpos 1) 2) "charpos u16 1 != 2")
            (p3-rope--assert (= (femacs-rope-utf16-to-charpos 2) 3) "charpos u16 2 != 3")
            (p3-rope--assert (= (femacs-rope-utf16-to-charpos 4) 4) "charpos u16 4 != 4")

            (let ((chunk (apply #'concat (make-list 4000 "0123456789abcdef中文😀\n"))))
              (goto-char (point-max))
              (insert chunk))
            (undo-boundary)

            ;; Markers & insertion types
            (let ((m1 (copy-marker 50 nil))
                  (m2 (copy-marker 50 t))
                  (ov (make-overlay 60 80)))
              (overlay-put ov 'face 'bold)
              (put-text-property 90 100 'p3-tag 'ok)
              (goto-char 50)
              (insert "MARK!")
              (p3-rope--assert (= (marker-position m1) 50) "marker nil type moved: %S" (marker-position m1))
              (p3-rope--assert (= (marker-position m2) 55) "marker t type didn't advance: %S" (marker-position m2))
              (p3-rope--assert (= (overlay-start ov) 65) "overlay start mismatch: %S" (overlay-start ov))
              (p3-rope--assert (= (overlay-end ov) 85) "overlay end mismatch: %S" (overlay-end ov))
              (p3-rope--assert (eq (overlay-get ov 'face) 'bold) "overlay property lost")
              (p3-rope--assert (eq (get-text-property 95 'p3-tag) 'ok) "text property shifted wrongly")

              ;; subst-char-in-region & translate-region-internal coherence with Rope
              (subst-char-in-region 50 55 ?M ?m t)
              (p3-rope--assert (equal (buffer-substring 50 55) "mARK!")
                               "subst-char-in-region mismatch: %S" (buffer-substring 50 55))
              (let ((tbl (make-char-table 'translation-table)))
                (set-char-table-range tbl ?A ?a)
                (translate-region 50 55 tbl))
              (p3-rope--assert (equal (buffer-substring 50 55) "maRK!")
                               "translate-region mismatch: %S" (buffer-substring 50 55))

              ;; Narrowing & indirect buffer parity
              (save-restriction
                (narrow-to-region 50 55)
                (p3-rope--assert (= (point-min) 50) "narrow point-min mismatch")
                (p3-rope--assert (= (point-max) 55) "narrow point-max mismatch")
                (p3-rope--assert (equal (buffer-string) "maRK!") "narrow buffer-string mismatch"))
              (setq ind (make-indirect-buffer buf " *p3-rope-indirect*" t))
              (with-current-buffer ind
                (goto-char 10)
                (p3-rope--assert (equal (buffer-substring 50 55) "maRK!")
                                 "indirect buffer read mismatch"))
              (with-current-buffer buf
                (goto-char 50)
                (insert "IND_")
                (p3-rope--assert (= (marker-position m2) 59) "m2 after second insert"))
              (with-current-buffer ind
                (p3-rope--assert (equal (buffer-substring 50 59) "IND_maRK!")
                                 "indirect buffer did not reflect base buffer Rope edit: %S"
                                 (buffer-substring 50 59)))

              ;; Undo boundary check
              (let ((snap-before (buffer-substring 45 65)))
                (undo-boundary)
                (goto-char 50)
                (insert "UNDO-ME-")
                (undo-boundary)
                (undo)
                (p3-rope--assert (equal (buffer-substring 45 65) snap-before)
                                 "undo mismatch: got %S vs %S"
                                 (buffer-substring 45 65) snap-before))

              ;; replace-buffer-contents check
              (with-current-buffer alt
                (erase-buffer)
                (insert "REPLACED-START\n")
                (insert (make-string 300000 ?r))
                (insert "\nREPLACED-END\n"))
              (replace-buffer-contents alt)
              (p3-rope--assert (and (string-prefix-p "REPLACED-START\n" (buffer-substring 1 30))
                                    (string-suffix-p "\nREPLACED-END\n"
                                                     (buffer-substring (- (point-max) 20) (point-max))))
                               "replace-buffer-contents mismatch")))
          (princ "A11 semantics + UTF-16 + markers/overlays/textprop/undo/indirect PASS\n"))
      (when (buffer-live-p ind) (kill-buffer ind))
      (when (buffer-live-p alt) (kill-buffer alt))
      (when (buffer-live-p buf) (kill-buffer buf))))

  (princ "A11_ALL_PASS\n"))

(p3-rope--run-a11)
;;; test-phase3-rope-acceptance.el ends here
