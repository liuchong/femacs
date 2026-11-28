;;; url-parse.el --- Uniform Resource Locator parser -*- lexical-binding: t -*-

;;; Commentary:
;; Self-contained RFC 3986 URL parser for headless `lisp' runtime environments.

;;; Code:

(eval-when-compile (require 'cl-lib))

(defvar url-parse-syntax-table
  (let ((table (copy-syntax-table emacs-lisp-mode-syntax-table)))
    (modify-syntax-entry ?' "\"" table)
    (modify-syntax-entry ?` "\"" table)
    (modify-syntax-entry ?< "(>" table)
    (modify-syntax-entry ?> ")<" table)
    (modify-syntax-entry ?/ " " table)
    table)
  "Syntax table used while parsing URLs.")

(cl-defstruct (url
               (:constructor nil)
               (:constructor url-parse-make-urlobj
                             (&optional type user password host portspec filename
                                        target attributes fullness))
               (:copier nil))
  type user password host portspec filename target attributes fullness
  silent (use-cookies t)
  (asynchronous t))

(declare-function url-unhex-string "url-util" (str &optional allow-newlines))

(defun url-port (urlobj)
  "Return the port number for URLOBJ, if explicitly present."
  (url-portspec urlobj))

(defun url-path-and-query (urlobj)
  "Return (PATH . QUERY) extracted from URLOBJ's filename slot."
  (let ((name (url-filename urlobj))
        path query)
    (when name
      (if (string-match "\\?" name)
          (setq path (substring name 0 (match-beginning 0))
                query (substring name (match-end 0)))
        (setq path name)))
    (cons path query)))

(defun url-recreate-url (urlobj)
  "Recreate a URL string from parsed URLOBJ."
  (let* ((type (url-type urlobj))
         (user (url-user urlobj))
         (pass (url-password urlobj))
         (host (url-host urlobj))
         (port (url-portspec urlobj))
         (file (if (and (string= "file" type)
                        (url-filename urlobj)
                        (string-match "^[A-Za-z]:[/\\]" (url-filename urlobj)))
                   (concat "/" (url-filename urlobj))
                 (url-filename urlobj)))
         (frag (url-target urlobj)))
    (concat (if type (concat type ":"))
            (if (url-fullness urlobj) "//")
            (if (or user pass)
                (concat user (if pass (concat ":" pass)) "@"))
            host
            (if port (format ":%d" port))
            (or file "/")
            (if frag (concat "#" frag)))))

(defun url--parse-unhex-host (host)
  "Decode percent-encoded bytes inside HOST."
  (let ((tmp "")
        (s host)
        (case-fold-search t))
    (while (string-match "%\\([0-9a-f][0-9a-f]\\)" s)
      (let* ((start (match-beginning 0))
             (code (string-to-number (match-string 1 s) 16)))
        (setq tmp (concat tmp (substring s 0 start) (byte-to-string code))
              s (substring s (match-end 0)))))
    (concat tmp s)))

;;;###autoload
(defun url-generic-parse-url (url)
  "Parse URL according to RFC 3986 into a `url' struct."
  (if (null url)
      (url-parse-make-urlobj)
    (with-temp-buffer
      (let ((deactivate-mark nil))
        (set-syntax-table url-parse-syntax-table)
        (erase-buffer)
        (insert url)
        (goto-char (point-min))
        (let ((save-pos (point))
              scheme user pass host port file fragment full
              (inhibit-read-only t))
          (when (looking-at "\\([a-zA-Z][-a-zA-Z0-9+.]*\\):")
            (goto-char (match-end 0))
            (setq save-pos (point))
            (setq scheme (downcase (match-string 1))))

          (when (looking-at "//")
            (setq full t)
            (forward-char 2)
            (setq save-pos (point))
            (skip-chars-forward "^/?#")
            (setq host (buffer-substring save-pos (point)))
            (if (string-match "^\\([^@]+\\)@" host)
                (setq user (match-string 1 host)
                      host (substring host (match-end 0))))
            (if (and user (string-match "\\`\\([^:]*\\):\\(.*\\)" user))
                (setq pass (match-string 2 user)
                      user (match-string 1 user)))
            (cond
             ((string-match "^\\(\\[[^]]+\\]\\)\\(?::\\([0-9]*\\)\\)?$" host)
              (setq port (match-string 2 host)
                    host (match-string 1 host)))
             ((string-match ":\\([0-9]*\\)$" host)
              (setq port (match-string 1 host)
                    host (substring host 0 (match-beginning 0)))))
            (cond ((equal port "")
                   (setq port nil))
                  (port
                   (setq port (string-to-number port))))
            (setq host (downcase host)))

          (setq save-pos (point))
          (when (and (string= "file" scheme)
                     (looking-at "/[A-Za-z]:[/\\]"))
            (forward-char)
            (setq save-pos (point)))
          (if (string= "data" scheme)
              (setq file (buffer-substring save-pos (point-max)))
            (skip-chars-forward "^?#")
            (when (looking-at "\\?")
              (skip-chars-forward "^#"))
            (setq file (buffer-substring save-pos (point)))
            (when (looking-at "#")
              (let ((opoint (point)))
                (forward-char 1)
                (setq fragment (buffer-substring (point) (point-max)))
                (delete-region opoint (point-max)))))

          (if (and host (string-match "%[0-9][0-9]" host))
              (setq host (if (fboundp 'url-unhex-string)
                             (url-unhex-string host)
                           (url--parse-unhex-host host))))

          (url-parse-make-urlobj scheme user pass host port file
                                 fragment nil full))))))

(provide 'url-parse)
;;; url-parse.el ends here
