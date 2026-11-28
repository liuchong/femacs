;;; calendar.el --- Minimal headless Gregorian date helpers -*- lexical-binding: t -*-

;;; Commentary:
;; Headless calendar date validation and field extraction helpers for standalone `lisp'.

;;; Code:

(defsubst calendar-extract-month (date)
  "Extract the month component of DATE (MONTH DAY YEAR)."
  (car date))

(defsubst calendar-extract-day (date)
  "Extract the day component of DATE (MONTH DAY YEAR)."
  (cadr date))

(defsubst calendar-extract-year (date)
  "Extract the year component of DATE (MONTH DAY YEAR)."
  (nth 2 date))

(defsubst calendar-leap-year-p (year)
  "Return non-nil if YEAR is a Gregorian leap year."
  (if (< year 0)
      (setq year (1- (abs year))))
  (and (zerop (% year 4))
       (or (not (zerop (% year 100)))
           (zerop (% year 400)))))

(defsubst calendar-last-day-of-month (month year)
  "Return the last day number in MONTH during YEAR."
  (if (and (= month 2) (calendar-leap-year-p year))
      29
    (aref [31 28 31 30 31 30 31 31 30 31 30 31] (1- month))))

(defun calendar-date-is-valid-p (date)
  "Return non-nil if DATE is a valid Gregorian (MONTH DAY YEAR) list."
  (when (and (listp date)
             (length= date 3))
    (let ((month (calendar-extract-month date))
          (day (calendar-extract-day date))
          (year (calendar-extract-year date)))
      (and (integerp month)
           (integerp day)
           (integerp year)
           (<= 1 month)
           (<= month 12)
           day
           year
           (<= 1 day)
           (<= day (calendar-last-day-of-month month year))
           (<= 1 year)))))

(defun calendar-date-equal (date1 date2)
  "Return non-nil if DATE1 and DATE2 represent the same calendar date."
  (and (= (calendar-extract-month date1) (calendar-extract-month date2))
       (= (calendar-extract-day date1) (calendar-extract-day date2))
       (= (calendar-extract-year date1) (calendar-extract-year date2))))

(provide 'calendar)
;;; calendar.el ends here
