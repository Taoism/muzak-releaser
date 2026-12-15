//! Delphi FormatDateTime subset (English names), as documented in the
//! original changelog: d dd ddd dddd m mm mmm mmmm yy yyyy h hh n nn / :

use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};

const SHORT_DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const LONG_DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const SHORT_MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const LONG_MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
    "November", "December",
];

pub fn format(dt: NaiveDateTime, fmt: &str) -> String {
    let chars: Vec<char> = fmt.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut last_was_hour = false;
    while i < chars.len() {
        let c = chars[i].to_ascii_lowercase();
        let run = chars[i..].iter().take_while(|x| x.to_ascii_lowercase() == c).count();
        match c {
            'd' => {
                let r = run.min(4);
                out.push_str(&match r {
                    1 => dt.day().to_string(),
                    2 => format!("{:02}", dt.day()),
                    3 => SHORT_DAYS[dt.weekday().num_days_from_monday() as usize].into(),
                    _ => LONG_DAYS[dt.weekday().num_days_from_monday() as usize].into(),
                });
                i += r;
                last_was_hour = false;
                continue;
            }
            'm' => {
                let r = run.min(4);
                if last_was_hour && r <= 2 {
                    out.push_str(&if r == 1 { dt.minute().to_string() } else { format!("{:02}", dt.minute()) });
                } else {
                    let m = dt.month0() as usize;
                    out.push_str(&match r {
                        1 => dt.month().to_string(),
                        2 => format!("{:02}", dt.month()),
                        3 => SHORT_MONTHS[m].into(),
                        _ => LONG_MONTHS[m].into(),
                    });
                }
                i += r;
                last_was_hour = false;
                continue;
            }
            'y' => {
                let r = if run >= 3 { 4.min(run) } else { 2.min(run) };
                out.push_str(&if r >= 3 { format!("{:04}", dt.year()) } else { format!("{:02}", dt.year() % 100) });
                i += r;
                last_was_hour = false;
                continue;
            }
            'h' => {
                let r = run.min(2);
                out.push_str(&if r == 1 { dt.hour().to_string() } else { format!("{:02}", dt.hour()) });
                i += r;
                last_was_hour = true;
                continue;
            }
            'n' => {
                let r = run.min(2);
                out.push_str(&if r == 1 { dt.minute().to_string() } else { format!("{:02}", dt.minute()) });
                i += r;
                continue;
            }
            's' => {
                let r = run.min(2);
                out.push_str(&if r == 1 { dt.second().to_string() } else { format!("{:02}", dt.second()) });
                i += r;
                continue;
            }
            '"' | '\'' => {
                // quoted literal
                let q = chars[i];
                i += 1;
                while i < chars.len() && chars[i] != q {
                    out.push(chars[i]);
                    i += 1;
                }
                i += 1;
                continue;
            }
            _ => out.push(chars[i]),
        }
        i += 1;
    }
    out
}

pub fn format_date(d: NaiveDate, fmt: &str) -> String {
    format(d.and_hms_opt(0, 0, 0).unwrap(), fmt)
}

/// Parse a user-entered date: yyyy-mm-dd, yyyy.mm.dd, dd.mm.yyyy, mm/dd/yyyy.
pub fn parse_date(s: &str) -> Option<NaiveDate> {
    let s = s.trim();
    for f in ["%Y-%m-%d", "%Y.%m.%d", "%d.%m.%Y", "%m/%d/%Y", "%Y%m%d", "%m-%d-%Y"] {
        if let Ok(d) = NaiveDate::parse_from_str(s, f) {
            return Some(d);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        let d = NaiveDate::from_ymd_opt(2014, 12, 23).unwrap();
        assert_eq!(format_date(d, "yyyy-mm-dd"), "2014-12-23");
        assert_eq!(format_date(d, "dd.mm.yyyy"), "23.12.2014");
        assert_eq!(format_date(d, "ddd, d mmmm yy"), "Tue, 23 December 14");
        assert_eq!(format_date(d, "mm-dd-yyyy"), "12-23-2014");
    }
}
