//! Repeating tasks: the Todoist-style phrase of a task line that says how often it comes back
//! (`every Friday`, `repeats monthly`, `every 2nd Tuesday at 3 pm`), and the next day it falls on.
//!
//! A phrase starts at `every`, `every!` or `repeats` (also `repeats:` and `repeat`), and runs to a
//! comma, a dash, `due`, a priority, a tag or the end of the line. Only a phrase that reads as a
//! whole is a repeat: `Read every chapter` is plain text. Nothing here reads the clock: the day is
//! always passed in.
//!
//! What it understands, case aside (`N` is a number, `other` is 2):
//!
//! - `day`, `daily`, `N days`, `week`, `weekly`, `N weeks`, `month`, `monthly`, `N months`,
//!   `year`, `yearly`, `annually`, `N years`
//! - `weekday` (Monday to Friday), `weekend` (Saturday and Sunday)
//! - `monday`, `mon, fri`, `tuesday and thursday`, `other monday`, `N weeks on monday`
//! - `2nd tuesday`, `first monday`, `last friday` (of each month), `15th`, `1st`, `last day`
//! - `jan 15`, `15 january` (each year)
//! - a time after any of them: `at 3 pm`, `at 15:30`, `at 9am`
//!
//! `every!` counts from the day the task is ticked rather than from its due date, as in Todoist.

use crate::markdown::{Date, add_months, day_number, day_of, month};

/// How often a task comes back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Every {
    /// Every `n` days.
    Days(u32),
    /// Every `n` weeks, on the days of `days` (bit 0 Monday to bit 6 Sunday), or on the due day's
    /// weekday when `days` is 0.
    Weeks(u32, u8),
    /// Every `n` months, on the due date's day of the month.
    Months(u32),
    /// Every `n` years, on the due date's day and month.
    Years(u32),
    /// The `nth` weekday of each month (Monday 0); `nth` -1 is the last one.
    NthWeekday(i8, u8),
    /// The day `day` of each month, brought back to the month's last day; -1 is the last day.
    MonthDay(i8),
    /// Each year on that month and day.
    Yearly(u32, u32),
}

/// A task's repeat: how often, the time of day if one is written, and whether it counts from the
/// day of completion (`every!`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repeat {
    pub every: Every,
    /// Hour (0 to 23) and minute.
    pub time: Option<(u8, u8)>,
    pub from_completion: bool,
}

/// A repeat phrase found in a text: its bytes `start..end` and what it means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub repeat: Repeat,
}

const WEEKDAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

const MONTH_NAMES: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

/// The weekday of `day`: Monday 0 to Sunday 6.
pub fn weekday_of(day: Date) -> u8 {
    // January 1st 1970 was a Thursday.
    (day_number(day) + 3).rem_euclid(7) as u8
}

fn add_days(day: Date, n: i64) -> Date {
    day_of(day_number(day) + n)
}

fn days_in(year: i32, m: u32) -> u32 {
    month(year, m, true).1
}

/// The repeat phrase of `text`, the text of a task line after its box. The words are matched in
/// order; the first that starts a phrase that reads wins. Words inside `skip` ranges (inline code)
/// are not read.
pub fn find(text: &str, skip: &[std::ops::Range<usize>]) -> Option<Found> {
    let words = words(text);
    for (k, &(start, word)) in words.iter().enumerate() {
        if skip.iter().any(|r| r.contains(&start)) {
            continue;
        }
        let lower = word.to_ascii_lowercase();
        let (rest_from, every_bang) = match lower.as_str() {
            "every" => (k + 1, false),
            "every!" => (k + 1, true),
            "repeats" | "repeat" | "repeats:" | "repeat:" => (k + 1, false),
            w if w.starts_with("repeats:") || w.starts_with("repeat:") => {
                // `repeats:every`: the phrase starts inside the word.
                let cut = w.find(':').unwrap() + 1;
                let (tail_start, tail) = (start + cut, &word[cut..]);
                let mut tokens: Vec<(usize, &str)> = vec![(tail_start, tail)];
                tokens.extend(words[k + 1..].iter().copied());
                if let Some(found) = phrase(text, start, &tokens, true, false) {
                    return Some(found);
                }
                continue;
            }
            _ => continue,
        };
        let loose = lower != "every" && lower != "every!";
        if let Some(found) = phrase(text, start, &words[rest_from..], loose, every_bang) {
            return Some(found);
        }
    }
    None
}

/// The repeat the words `tokens` start, the phrase starting at byte `start` of `text`. `loose`:
/// the phrase came after `repeats`, so it may start with `every` or be a bare `daily`.
fn phrase(
    text: &str,
    start: usize,
    tokens: &[(usize, &str)],
    loose: bool,
    bang: bool,
) -> Option<Found> {
    let mut tokens = tokens;
    let mut bang = bang;
    if loose && let Some(&(_, first)) = tokens.first() {
        let first = clean(first).to_ascii_lowercase();
        if first == "every" || first == "every!" {
            bang |= first == "every!";
            tokens = &tokens[1..];
        }
    }
    // The words up to the phrase's end: a word ending in `,` or `;` is the last, `due`, a priority,
    // a tag and a dash stop it before them.
    let mut taken: Vec<(usize, &str)> = Vec::new();
    for (i, &(at, word)) in tokens.iter().enumerate() {
        let lower = word.to_ascii_lowercase();
        if lower.starts_with("due")
            || lower.starts_with('#')
            || matches!(lower.as_str(), "-" | "—" | "–" | "p1" | "p2" | "p3" | "p4")
        {
            break;
        }
        // A comma ends the phrase, unless a list of weekdays goes on: `every mon, fri`.
        let goes_on = word.ends_with(',')
            && weekday(lower.trim_end_matches(',')).is_some()
            && tokens.get(i + 1).is_some_and(|&(_, next)| {
                let next = clean(next).to_ascii_lowercase();
                weekday(&next).is_some() || next == "and"
            });
        let last = word.ends_with([',', ';', '.']) && !goes_on;
        let core = clean(word);
        if !core.is_empty() {
            taken.push((at, core));
        }
        if last {
            break;
        }
    }
    // The longest run of words that reads as a repeat.
    for n in (1..=taken.len()).rev() {
        let words: Vec<String> = taken[..n]
            .iter()
            .map(|(_, w)| w.to_ascii_lowercase())
            .collect();
        if let Some((every, time)) = parse(&words) {
            let (at, last) = taken[n - 1];
            let end = at + last.len();
            debug_assert!(end <= text.len());
            return Some(Found {
                start,
                end,
                repeat: Repeat {
                    every,
                    time,
                    from_completion: bang,
                },
            });
        }
    }
    None
}

/// The word without the punctuation that ends a clause.
fn clean(word: &str) -> &str {
    word.trim_end_matches([',', ';', '.'])
}

/// The whitespace-separated words of `text`, with their byte offsets in it.
fn words(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        match (c.is_whitespace(), start) {
            (false, None) => start = Some(i),
            (true, Some(s)) => {
                out.push((s, &text[s..i]));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, &text[s..]));
    }
    out
}

/// What the lowercase words `w` (after `every`) say: how often, and the time of day.
fn parse(w: &[String]) -> Option<(Every, Option<(u8, u8)>)> {
    // A time at the end: `at 3 pm`, `at 15:30`, `at 9am`.
    let (body, time) = match w.iter().position(|x| x == "at") {
        Some(i) => (&w[..i], Some(time(&w[i + 1..])?)),
        None => (w, None),
    };
    // Words such as `and` between weekdays, and the commas of `mon,fri`, fold away.
    let body: Vec<String> = body
        .iter()
        .flat_map(|x| x.split(',').map(str::to_string).collect::<Vec<_>>())
        .filter(|x| !x.is_empty() && x != "and" && x != "&")
        .collect();
    Some((every(&body)?, time))
}

fn every(w: &[String]) -> Option<Every> {
    let n_of = |s: &str| -> Option<u32> {
        match s {
            "other" => Some(2),
            _ => s.parse().ok().filter(|&n| (1..=999).contains(&n)),
        }
    };
    match w {
        [one] => match one.as_str() {
            "day" | "daily" => Some(Every::Days(1)),
            "week" | "weekly" => Some(Every::Weeks(1, 0)),
            "month" | "monthly" => Some(Every::Months(1)),
            "year" | "yearly" | "annually" => Some(Every::Years(1)),
            "weekday" | "weekdays" | "workday" | "workdays" => Some(Every::Weeks(1, 0b0011111)),
            "weekend" | "weekends" => Some(Every::Weeks(1, 0b1100000)),
            other => {
                if let Some(d) = day_of_month(other) {
                    return Some(Every::MonthDay(d));
                }
                weekday(other).map(|d| Every::Weeks(1, 1 << d))
            }
        },
        [a, b] if a == "weekend" && (b == "day" || b == "days") => Some(Every::Weeks(1, 0b1100000)),
        [a, b] if a == "last" && b == "day" => Some(Every::MonthDay(-1)),
        [a, b] if n_of(a).is_some() && unit(b).is_some() => {
            let n = n_of(a)?;
            Some(match unit(b)? {
                'd' => Every::Days(n),
                'w' => Every::Weeks(n, 0),
                'm' => Every::Months(n),
                _ => Every::Years(n),
            })
        }
        [a, b] if a == "other" && weekday(b).is_some() => Some(Every::Weeks(2, 1 << weekday(b)?)),
        [a, b] if ordinal(a).is_some() && weekday(b).is_some() => {
            Some(Every::NthWeekday(ordinal(a)?, weekday(b)?))
        }
        [a, b] if month_of(a).is_some() && day_of_month(b).is_some_and(|d| d > 0) => {
            Some(Every::Yearly(month_of(a)?, day_of_month(b)? as u32))
        }
        [a, b] if month_of(b).is_some() && day_of_month(a).is_some_and(|d| d > 0) => {
            Some(Every::Yearly(month_of(b)?, day_of_month(a)? as u32))
        }
        // `2 weeks on monday`, `week on mon fri`.
        [a, b, c, rest @ ..] if n_of(a).is_some() && unit(b) == Some('w') && c == "on" => {
            Some(Every::Weeks(n_of(a)?, day_set(rest)?))
        }
        [a, b, rest @ ..] if unit(a) == Some('w') && b == "on" => {
            Some(Every::Weeks(1, day_set(rest)?))
        }
        // `mon fri`, `tuesday thursday`.
        many if many.len() >= 2 => Some(Every::Weeks(1, day_set(many)?)),
        _ => None,
    }
}

/// The weekdays of the words, as bits; `None` unless every word is one.
fn day_set(w: &[String]) -> Option<u8> {
    if w.is_empty() {
        return None;
    }
    w.iter()
        .try_fold(0u8, |set, x| weekday(x).map(|d| set | 1 << d))
}

/// `d`, `w`, `m` or `y` for a unit word (`days`, `week`…).
fn unit(s: &str) -> Option<char> {
    match s {
        "day" | "days" => Some('d'),
        "week" | "weeks" => Some('w'),
        "month" | "months" => Some('m'),
        "year" | "years" => Some('y'),
        _ => None,
    }
}

/// Monday 0 for `monday`, `mon`, `tues`, `thurs`…
fn weekday(s: &str) -> Option<u8> {
    let s = s
        .strip_suffix('s')
        .filter(|x| x.ends_with("day"))
        .unwrap_or(s);
    if s.len() < 3 {
        return None;
    }
    WEEKDAYS
        .iter()
        .position(|d| d.starts_with(s) && (s.len() <= 5 || *d == s))
        .map(|d| d as u8)
}

/// 1 for `january`, `jan`; `may` is May.
fn month_of(s: &str) -> Option<u32> {
    if s.len() < 3 {
        return None;
    }
    MONTH_NAMES
        .iter()
        .position(|m| m.starts_with(s) && (s.len() <= 4 || *m == s))
        .map(|m| m as u32 + 1)
}

/// `first` 1, `2nd` 2, `last` -1, up to the fifth.
fn ordinal(s: &str) -> Option<i8> {
    match s {
        "first" | "1st" => Some(1),
        "second" | "2nd" => Some(2),
        "third" | "3rd" => Some(3),
        "fourth" | "4th" => Some(4),
        "fifth" | "5th" => Some(5),
        "last" => Some(-1),
        _ => None,
    }
}

/// A day of the month: `15`, `15th`, `1st`, `22nd`, `3rd`; -1 for `last`.
fn day_of_month(s: &str) -> Option<i8> {
    let digits = s.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let suffix = &s[digits.len()..];
    if !matches!(suffix, "" | "st" | "nd" | "rd" | "th") || digits.is_empty() {
        return None;
    }
    let d: u8 = digits.parse().ok()?;
    (1..=31).contains(&d).then_some(d as i8)
}

/// `3 pm`, `3pm`, `15:30`, `9:05am`, `noon`: hour and minute.
fn time(w: &[String]) -> Option<(u8, u8)> {
    let joined = w.concat();
    let s = joined.as_str();
    if s == "noon" {
        return Some((12, 0));
    }
    if s == "midnight" {
        return Some((0, 0));
    }
    let (clock, half) = if let Some(c) = s.strip_suffix("am") {
        (c, Some(false))
    } else if let Some(c) = s.strip_suffix("pm") {
        (c, Some(true))
    } else {
        (s, None)
    };
    let (h, m) = match clock.split_once(':') {
        Some((h, m)) => (h.parse::<u8>().ok()?, m.parse::<u8>().ok()?),
        None => (clock.parse::<u8>().ok()?, 0),
    };
    if m > 59 || clock.is_empty() {
        return None;
    }
    let h = match half {
        Some(pm) if (1..=12).contains(&h) => h % 12 + if pm { 12 } else { 0 },
        Some(_) => return None,
        None if h <= 23 => h,
        None => return None,
    };
    Some((h, m))
}

impl Every {
    /// Whether the repeat is a plain interval (`every 3 days`), which counts from its own due date
    /// rather than falling on set days.
    fn interval(self) -> bool {
        matches!(
            self,
            Every::Days(_) | Every::Weeks(_, 0) | Every::Months(_) | Every::Years(_)
        )
    }

    /// The first day after `day` that the repeat falls on.
    pub fn after(self, day: Date) -> Date {
        match self {
            Every::Days(n) => add_days(day, i64::from(n)),
            Every::Weeks(n, 0) => add_days(day, 7 * i64::from(n)),
            Every::Weeks(n, set) => {
                let wd = weekday_of(day);
                // A later day of the same week.
                if let Some(d) = (wd + 1..7).find(|d| set & 1 << d != 0) {
                    return add_days(day, i64::from(d - wd));
                }
                // The first day of the set, `n` weeks on.
                let first = (0..7).find(|d| set & 1 << d != 0).unwrap_or(0);
                let monday = add_days(day, -i64::from(wd));
                add_days(monday, 7 * i64::from(n) + i64::from(first))
            }
            Every::Months(n) => add_months(day, n as i32),
            Every::Years(n) => add_months(day, 12 * n as i32),
            Every::NthWeekday(nth, wd) => {
                let (y, m, _) = day;
                let this = nth_weekday(y, m, nth, wd);
                if this.is_some_and(|d| d > day) {
                    return this.unwrap();
                }
                // The next month that has it (a fifth weekday is not in every month).
                (1..=24)
                    .find_map(|k| {
                        let (y, m, _) = add_months((y, m, 1), k);
                        nth_weekday(y, m, nth, wd)
                    })
                    .unwrap_or(add_days(day, 28))
            }
            Every::MonthDay(d) => {
                let (y, m, _) = day;
                let on = |y: i32, m: u32| {
                    let last = days_in(y, m);
                    let day = if d < 0 { last } else { (d as u32).min(last) };
                    (y, m, day)
                };
                let this = on(y, m);
                if this > day {
                    return this;
                }
                let (y, m, _) = add_months((y, m, 1), 1);
                on(y, m)
            }
            Every::Yearly(m, d) => {
                let (y, ..) = day;
                let on = |y: i32| (y, m, d.min(days_in(y, m)));
                if on(y) > day { on(y) } else { on(y + 1) }
            }
        }
    }

    /// The first day on or after `today` that the repeat falls on, for a task with no due date yet.
    pub fn first_from(self, today: Date) -> Date {
        if self.interval() {
            today
        } else {
            self.after(add_days(today, -1))
        }
    }
}

/// The `nth` (1 to 5, or -1 for the last) weekday `wd` of the month, if it has one.
fn nth_weekday(year: i32, m: u32, nth: i8, wd: u8) -> Option<Date> {
    let len = days_in(year, m);
    let first = weekday_of((year, m, 1));
    let first_wd = 1 + (7 + u32::from(wd) - u32::from(first)) % 7;
    let day = if nth < 0 {
        first_wd + (len - first_wd) / 7 * 7
    } else {
        first_wd + 7 * (nth as u32 - 1)
    };
    (day <= len).then_some((year, m, day))
}

impl Repeat {
    /// The due date a task gets when it is ticked on `today`: the next day of the repeat after its
    /// due date (or after today for `every!` and a task with no date), never today or earlier, so that
    /// a late task moves to the future.
    pub fn next(self, due: Option<Date>, today: Date) -> Date {
        let start = match (due, self.from_completion) {
            (Some(d), false) => d,
            _ => today,
        };
        let mut next = self.every.after(start);
        // Catch up with today: a bounded walk, so that a daily task years late still ends.
        let mut steps = 0;
        while next <= today && steps < 4000 {
            next = self.every.after(next);
            steps += 1;
        }
        if next <= today {
            next = self.every.first_from(add_days(today, 1));
        }
        next
    }

    /// The repeat in short words, as a chip says it: `Every Friday`, `Every 2 weeks`, with its time.
    pub fn label(self) -> String {
        let cap = |s: &str| {
            let mut c = s.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        };
        let plural = |n: u32, one: &str, many: &str| match n {
            1 => format!("Every {one}"),
            2 => format!("Every other {one}"),
            n => format!("Every {n} {many}"),
        };
        let mut s = match self.every {
            Every::Days(n) => plural(n, "day", "days"),
            Every::Weeks(n, 0) => plural(n, "week", "weeks"),
            Every::Weeks(1, 0b0011111) => "Every weekday".to_string(),
            Every::Weeks(1, 0b1100000) => "Every weekend".to_string(),
            Every::Weeks(n, set) => {
                let days: Vec<String> = (0..7)
                    .filter(|d| set & 1 << d != 0)
                    .map(|d| cap(&WEEKDAYS[d as usize][..3]))
                    .collect();
                match n {
                    1 => format!("Every {}", days.join(", ")),
                    2 => format!("Every other {}", days.join(", ")),
                    n => format!("Every {n} weeks on {}", days.join(", ")),
                }
            }
            Every::Months(n) => plural(n, "month", "months"),
            Every::Years(n) => plural(n, "year", "years"),
            Every::NthWeekday(nth, wd) => {
                let which = match nth {
                    -1 => "last".to_string(),
                    1 => "1st".to_string(),
                    2 => "2nd".to_string(),
                    3 => "3rd".to_string(),
                    n => format!("{n}th"),
                };
                format!("Every {which} {}", cap(&WEEKDAYS[wd as usize][..3]))
            }
            Every::MonthDay(-1) => "Every last day".to_string(),
            Every::MonthDay(d) => format!("Every {d}{}", suffix(d as u32)),
            Every::Yearly(m, d) => {
                format!("Every {} {d}", cap(&MONTH_NAMES[m as usize - 1][..3]))
            }
        };
        if let Some((h, m)) = self.time {
            s.push_str(&format!(" at {}", clock(h, m)));
        }
        s
    }
}

fn suffix(d: u32) -> &'static str {
    match (d % 10, d % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    }
}

/// `3 PM`, `3:30 PM`, `12 AM`.
pub fn clock(h: u8, m: u8) -> String {
    let (hour, half) = match h {
        0 => (12, "AM"),
        1..=11 => (h, "AM"),
        12 => (12, "PM"),
        _ => (h - 12, "PM"),
    };
    match m {
        0 => format!("{hour} {half}"),
        m => format!("{hour}:{m:02} {half}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rep(text: &str) -> Option<Repeat> {
        find(text, &[]).map(|f| f.repeat)
    }

    fn every(text: &str) -> Every {
        rep(text)
            .unwrap_or_else(|| panic!("no repeat in {text:?}"))
            .every
    }

    #[test]
    fn reads_the_phrases_of_the_vault() {
        // The lines of the user's notes.
        let f = find(
            "Do an outdoor activity — repeats every Friday, due:2026-12-11 p1 #health",
            &[],
        )
        .unwrap();
        assert_eq!(f.repeat.every, Every::Weeks(1, 1 << 4));
        assert_eq!(
            &"Do an outdoor activity — repeats every Friday, due:2026-12-11 p1 #health"
                [f.start..f.end],
            "repeats every Friday"
        );
        let line = "Meet - repeats:every 2nd Tuesday at 3 pm, due: 2027-02-09";
        let f = find(line, &[]).unwrap();
        assert_eq!(f.repeat.every, Every::NthWeekday(2, 1));
        assert_eq!(f.repeat.time, Some((15, 0)));
        assert_eq!(&line[f.start..f.end], "repeats:every 2nd Tuesday at 3 pm");
        assert_eq!(
            every("Pay rent — repeats monthly, due 2027-01-01"),
            Every::Months(1)
        );
    }

    #[test]
    fn reads_todoist_patterns() {
        assert_eq!(every("x every day"), Every::Days(1));
        assert_eq!(every("x every 3 days"), Every::Days(3));
        assert_eq!(every("x every other week"), Every::Weeks(2, 0));
        assert_eq!(every("x every weekday"), Every::Weeks(1, 0b0011111));
        assert_eq!(every("x every weekend"), Every::Weeks(1, 0b1100000));
        assert_eq!(every("x every mon, fri"), Every::Weeks(1, 0b10001));
        assert_eq!(
            every("x every tuesday and thursday"),
            Every::Weeks(1, 0b1010)
        );
        assert_eq!(every("x every other monday"), Every::Weeks(2, 1));
        assert_eq!(every("x every 2 weeks on sat"), Every::Weeks(2, 1 << 5));
        assert_eq!(every("x every last friday"), Every::NthWeekday(-1, 4));
        assert_eq!(every("x every 15th"), Every::MonthDay(15));
        assert_eq!(every("x every last day"), Every::MonthDay(-1));
        assert_eq!(every("x every jan 15"), Every::Yearly(1, 15));
        assert_eq!(every("x every 3 march"), Every::Yearly(3, 3));
        assert_eq!(every("x every year"), Every::Years(1));
        assert_eq!(every("x repeats yearly"), Every::Years(1));
        assert_eq!(rep("x every day at 9:30am").unwrap().time, Some((9, 30)));
        assert!(rep("x every! 2 days").unwrap().from_completion);
    }

    #[test]
    fn plain_words_are_not_a_repeat() {
        assert_eq!(rep("Read every chapter"), None);
        assert_eq!(rep("Every person counts"), None);
        assert_eq!(rep("Fix the repeat button"), None);
        assert_eq!(rep("no phrase here"), None);
    }

    #[test]
    fn the_phrase_ends_before_the_rest_of_the_line() {
        let line = "Water plants every 3 days p2 #home";
        let f = find(line, &[]).unwrap();
        assert_eq!(&line[f.start..f.end], "every 3 days");
        let line = "Stretch every day - morning";
        let f = find(line, &[]).unwrap();
        assert_eq!(&line[f.start..f.end], "every day");
    }

    #[test]
    fn next_days_follow_the_calendar() {
        let fri = Repeat {
            every: Every::Weeks(1, 1 << 4),
            time: None,
            from_completion: false,
        };
        // 2026-12-11 is a Friday; ticked on its day, it moves a week on.
        assert_eq!(weekday_of((2026, 12, 11)), 4);
        assert_eq!(
            fri.next(Some((2026, 12, 11)), (2026, 12, 11)),
            (2026, 12, 18)
        );
        // Ticked late, it moves to the next Friday after today.
        assert_eq!(
            fri.next(Some((2026, 12, 4)), (2026, 12, 12)),
            (2026, 12, 18)
        );
        // The 2nd Tuesday of each month.
        let second = Repeat {
            every: Every::NthWeekday(2, 1),
            time: None,
            from_completion: false,
        };
        assert_eq!(second.next(Some((2027, 2, 9)), (2027, 2, 9)), (2027, 3, 9));
        assert_eq!(second.every.first_from((2026, 12, 12)), (2027, 1, 12));
        // A month's last day, and a 31st in a short month.
        assert_eq!(Every::MonthDay(-1).after((2027, 1, 31)), (2027, 2, 28));
        assert_eq!(Every::MonthDay(31).after((2027, 1, 31)), (2027, 2, 28));
        assert_eq!(Every::Months(1).after((2027, 1, 31)), (2027, 2, 28));
        assert_eq!(Every::Yearly(2, 29).after((2027, 3, 1)), (2028, 2, 29));
        // Weekdays skip the weekend.
        let wd = Every::Weeks(1, 0b0011111);
        assert_eq!(wd.after((2026, 12, 11)), (2026, 12, 14));
        // Every other Monday jumps two weeks from the last one.
        assert_eq!(Every::Weeks(2, 1).after((2026, 12, 14)), (2026, 12, 28));
        // An interval keeps its phase while it catches up.
        let three = Repeat {
            every: Every::Days(3),
            time: None,
            from_completion: false,
        };
        assert_eq!(
            three.next(Some((2026, 12, 1)), (2026, 12, 12)),
            (2026, 12, 13)
        );
        // `every!` counts from the day of the tick.
        let bang = Repeat {
            every: Every::Days(3),
            time: None,
            from_completion: true,
        };
        assert_eq!(
            bang.next(Some((2026, 12, 1)), (2026, 12, 12)),
            (2026, 12, 15)
        );
        // A daily task years late still ends, on tomorrow.
        let daily = Repeat {
            every: Every::Days(1),
            time: None,
            from_completion: false,
        };
        assert_eq!(
            daily.next(Some((2000, 1, 1)), (2026, 12, 12)),
            (2026, 12, 13)
        );
    }

    #[test]
    fn labels_read_like_todoist() {
        assert_eq!(
            rep("x every 2nd tuesday at 3 pm").unwrap().label(),
            "Every 2nd Tue at 3 PM"
        );
        assert_eq!(rep("x every mon, fri").unwrap().label(), "Every Mon, Fri");
        assert_eq!(rep("x every 3 days").unwrap().label(), "Every 3 days");
        assert_eq!(rep("x every 22nd").unwrap().label(), "Every 22nd");
    }
}
