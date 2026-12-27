//! Pure scheduling rules (no Windows calls), so they can be unit tested.

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub struct Date {
    pub y: i32,
    pub m: u32,
    pub d: u32,
}

impl Date {
    pub fn days_in_month(y: i32, m: u32) -> u32 {
        match m {
            4 | 6 | 9 | 11 => 30,
            2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
            2 => 28,
            _ => 31,
        }
    }
    pub fn prev(self) -> Date {
        if self.d > 1 {
            Date { d: self.d - 1, ..self }
        } else if self.m > 1 {
            Date { y: self.y, m: self.m - 1, d: Date::days_in_month(self.y, self.m - 1) }
        } else {
            Date { y: self.y - 1, m: 12, d: 31 }
        }
    }
    pub fn parse(s: &str) -> Option<Date> {
        let mut p = s.trim().split('-');
        let y: i32 = p.next()?.parse().ok()?;
        let m: u32 = p.next()?.parse().ok()?;
        let d: u32 = p.next()?.parse().ok()?;
        let ok = p.next().is_none()
            && (2000..=2999).contains(&y)
            && (1..=12).contains(&m)
            && d >= 1
            && d <= Date::days_in_month(y, m);
        if ok { Some(Date { y, m, d }) } else { None }
    }
    pub fn text(self) -> String {
        format!("{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }
}

/// Accepts "9:00 PM", "9pm", "21:00", "8:30 am". Returns minutes after midnight.
pub fn parse_time(s: &str) -> Option<u32> {
    let mut t: String = s.chars().filter(|c| !c.is_whitespace() && *c != '.').collect();
    t.make_ascii_lowercase();
    let (body, half) = if let Some(b) = t.strip_suffix("am") {
        (b, Some(0))
    } else if let Some(b) = t.strip_suffix("pm") {
        (b, Some(12))
    } else {
        (t.as_str(), None)
    };
    let (h, m) = match body.split_once(':') {
        Some((h, m)) if m.len() == 2 => (h, m.parse::<u32>().ok()?),
        Some(_) => return None,
        None if half.is_some() => (body, 0),
        None => return None,
    };
    let mut h: u32 = h.parse().ok()?;
    if let Some(add) = half {
        if !(1..=12).contains(&h) {
            return None;
        }
        h = h % 12 + add;
    }
    if h < 24 && m < 60 { Some(h * 60 + m) } else { None }
}

pub fn show_time(min: u32) -> String {
    let h = match (min / 60) % 12 {
        0 => 12,
        h => h,
    };
    format!("{}:{:02} {}", h, min % 60, if min < 720 { "AM" } else { "PM" })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Alarm {
    /// Minutes before closing. Negative means after closing.
    pub before: i32,
    pub file: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Holiday {
    pub date: Date,
    /// None = store closed all day.
    pub close: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub close: u32,
    pub unmute: u32,
    pub alarms: Vec<Alarm>,
    pub holidays: Vec<Holiday>,
}

impl Default for Config {
    fn default() -> Self {
        let a = |before, f: &str| Alarm { before, file: format!("audio\\{f}") };
        Config {
            close: 21 * 60,
            unmute: 8 * 60 + 30,
            alarms: vec![
                a(30, "1_thirty_minutes.wav"),
                a(15, "2_fifteen_minutes.wav"),
                a(10, "3_ten_minutes.wav"),
                a(5, "4_five_minutes.wav"),
                a(0, "5_now_closed.wav"),
                a(-5, "6_final_call.wav"),
            ],
            holidays: Vec::new(),
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Config {
        let def = Config::default();
        let mut c = Config { alarms: Vec::new(), ..def.clone() };
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Some((key, val)) = line.trim().split_once('=') else { continue };
            match key {
                "close" => c.close = parse_time(val).unwrap_or(c.close),
                "unmute" => c.unmute = parse_time(val).unwrap_or(c.unmute),
                "alarm" => {
                    if let Some((b, f)) = val.split_once('|') {
                        if let Ok(before) = b.trim().parse() {
                            c.alarms.push(Alarm { before, file: f.trim().to_string() });
                        }
                    }
                }
                "holiday" => {
                    if let Some((d, t)) = val.split_once('|') {
                        let close = parse_time(t);
                        if let Some(date) = Date::parse(d) {
                            if close.is_some() || t.trim() == "closed" {
                                c.set_holiday(Holiday { date, close });
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if c.alarms.is_empty() {
            c.alarms = def.alarms;
        }
        c.sort_alarms();
        c
    }

    pub fn to_text(&self) -> String {
        let hm = |m: u32| format!("{:02}:{:02}", m / 60, m % 60);
        let mut s = format!("close={}\r\nunmute={}\r\n", hm(self.close), hm(self.unmute));
        for a in &self.alarms {
            s += &format!("alarm={}|{}\r\n", a.before, a.file);
        }
        for h in &self.holidays {
            let t = h.close.map(hm).unwrap_or_else(|| "closed".into());
            s += &format!("holiday={}|{}\r\n", h.date.text(), t);
        }
        s
    }

    pub fn sort_alarms(&mut self) {
        self.alarms.sort_by_key(|a| -a.before);
    }

    pub fn set_holiday(&mut self, h: Holiday) {
        self.holidays.retain(|x| x.date != h.date);
        self.holidays.push(h);
        self.holidays.sort_by_key(|x| x.date);
    }

    pub fn closing(&self, date: Date) -> Option<u32> {
        match self.holidays.iter().find(|h| h.date == date) {
            Some(h) => h.close,
            None => Some(self.close),
        }
    }

    /// Clock time (minutes) of one alarm on a date, if the store is open that day.
    pub fn alarm_time(&self, date: Date, a: &Alarm) -> Option<u32> {
        let t = self.closing(date)? as i32 - a.before;
        if (0..1440).contains(&t) { Some(t as u32) } else { None }
    }

    /// The alarm that became due in (last, now], in seconds after midnight.
    /// Alarms more than 90 seconds late are dropped.
    pub fn due(&self, date: Date, last: u32, now: u32) -> Option<usize> {
        self.alarms
            .iter()
            .enumerate()
            .filter_map(|(i, a)| self.alarm_time(date, a).map(|t| (i, t * 60)))
            .filter(|&(_, t)| t > last && t <= now && now - t < 90)
            .max_by_key(|&(_, t)| t)
            .map(|(i, _)| i)
    }

    /// If the music should be off for the night, the date of that closing.
    pub fn closed_night(&self, date: Date, min: u32) -> Option<Date> {
        if matches!(self.closing(date), Some(c) if min >= c) {
            return Some(date);
        }
        let y = date.prev();
        if min < self.unmute && self.closing(y).is_some() {
            return Some(y);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }
    fn hm(h: u32, m: u32) -> u32 {
        h * 60 + m
    }

    #[test]
    fn times() {
        assert_eq!(parse_time("9:00 PM"), Some(hm(21, 0)));
        assert_eq!(parse_time("9pm"), Some(hm(21, 0)));
        assert_eq!(parse_time("8:30 a.m."), Some(hm(8, 30)));
        assert_eq!(parse_time("12:00 am"), Some(0));
        assert_eq!(parse_time("21:05"), Some(hm(21, 5)));
        for bad in ["", "9", "25:00", "13pm", "9:5", "abc"] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
        assert_eq!(show_time(hm(21, 5)), "9:05 PM");
    }

    #[test]
    fn default_alarm_times() {
        let c = Config::default();
        let t: Vec<String> = c
            .alarms
            .iter()
            .map(|a| show_time(c.alarm_time(d("2026-12-28"), a).unwrap()))
            .collect();
        assert_eq!(t, ["8:30 PM", "8:45 PM", "8:50 PM", "8:55 PM", "9:00 PM", "9:05 PM"]);
    }

    #[test]
    fn fires_once_and_not_late() {
        let c = Config::default();
        let day = d("2026-12-28");
        let at = hm(20, 30) * 60;
        assert_eq!(c.due(day, at - 1, at), Some(0));
        assert_eq!(c.due(day, at, at + 1), None);
        assert_eq!(c.due(day, at - 600, at + 600), None);
    }

    #[test]
    fn overnight_mute() {
        let c = Config::default();
        let day = d("2026-12-28");
        assert_eq!(c.closed_night(day, hm(20, 59)), None);
        assert_eq!(c.closed_night(day, hm(21, 0)), Some(day));
        assert_eq!(c.closed_night(day, hm(8, 29)), Some(day.prev()));
        assert_eq!(c.closed_night(day, hm(8, 30)), None);
    }

    #[test]
    fn holidays() {
        let mut c = Config::default();
        c.set_holiday(Holiday { date: d("2026-12-31"), close: Some(hm(19, 0)) });
        c.set_holiday(Holiday { date: d("2027-01-01"), close: None });
        assert_eq!(c.alarm_time(d("2026-12-31"), &c.alarms[0]), Some(hm(18, 30)));
        assert_eq!(c.alarm_time(d("2027-01-01"), &c.alarms[0]), None);
        assert_eq!(c.closed_night(d("2027-01-01"), hm(7, 0)), Some(d("2026-12-31")));
        assert_eq!(c.closed_night(d("2027-01-01"), hm(22, 0)), None);
        assert_eq!(c.closed_night(d("2027-01-02"), hm(7, 0)), None);
        assert_eq!(Config::parse(&c.to_text()), c);
    }
}
