;;; url-util.el --- URL encoding and unhex utilities -*- lexical-binding: t -*-

;;; Commentary:
;; Headless URL percent-encoding/decoding utilities for standalone `lisp'.

;;; Code:

(require 'url-parse)

(defun url-unhex (x)
  "Convert hex digit character X to its integer value (0..15)."
  (if (> x ?9)
      (if (>= x ?a)
          (+ 10 (- x ?a))
        (+ 10 (- x ?A)))
    (- x ?0)))

;;;###autoload
(defun url-unhex-string (str &optional allow-newlines)
  "Decode %XX sequences in STR.
When ALLOW-NEWLINES is nil, CR and LF bytes decode to spaces."
  (setq str (or str ""))
  (let ((tmp "")
        (case-fold-search t))
    (while (string-match "%[0-9a-f][0-9a-f]" str)
      (let* ((start (match-beginning 0))
             (ch1 (url-unhex (elt str (+ start 1))))
             (code (+ (* 16 ch1)
                      (url-unhex (elt str (+ start 2))))))
        (setq tmp (concat
                   tmp (substring str 0 start)
                   (cond
                    (allow-newlines
                     (byte-to-string code))
                    ((or (= code ?\n) (= code ?\r))
                     " ")
                    (t (byte-to-string code))))
              str (substring str (match-end 0)))))
    (concat tmp str)))

(defvar url-unreserved-chars
  '(?a ?b ?c ?d ?e ?f ?g ?h ?i ?j ?k ?l ?m ?n ?o ?p ?q ?r ?s ?t ?u ?v ?w ?x ?y ?z
    ?A ?B ?C ?D ?E ?F ?G ?H ?I ?J ?K ?L ?M ?N ?O ?P ?Q ?R ?S ?T ?U ?V ?W ?X ?Y ?Z
    ?0 ?1 ?2 ?3 ?4 ?5 ?6 ?7 ?8 ?9
    ?- ?_ ?. ?~)
  "Unreserved characters per RFC 3986 section 2.3.")

(defconst url-encoding-table
  (let ((vec (make-vector 256 nil)))
    (dotimes (byte 256)
      (aset vec byte (format "%%%02X" byte)))
    vec)
  "Vector mapping bytes 0..255 to uppercase percent-encoded strings.")

(defun url--allowed-chars (char-list)
  "Build a 256-slot lookup vector marking CHAR-LIST characters allowed."
  (let ((vec (make-vector 256 nil)))
    (dolist (byte char-list)
      (ignore-errors (aset vec byte t)))
    vec))

;;;###autoload
(defun url-hexify-string (string &optional allowed-chars)
  "URI-encode STRING using ALLOWED-CHARS (default `url-unreserved-chars')."
  (if allowed-chars
      (unless (vectorp allowed-chars)
        (setq allowed-chars (url--allowed-chars allowed-chars)))
    (setq allowed-chars (url--allowed-chars url-unreserved-chars)))
  (mapconcat (lambda (byte)
               (if (aref allowed-chars byte)
                   (char-to-string byte)
                 (aref url-encoding-table byte)))
             (if (multibyte-string-p string)
                 (encode-coding-string string 'utf-8)
               string)))

(provide 'url-util)
;;; url-util.el ends here
