use windows::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};

pub struct Clock(SYSTEMTIME);

impl Clock {
    pub fn now() -> Self {
        Self(unsafe { GetLocalTime() })
    }

    pub fn until_next_second(&self) -> std::time::Duration {
        std::time::Duration::from_millis(1020 - u64::from(self.0.wMilliseconds))
    }

    pub fn time(&self, twelve_hour: bool, seconds: bool) -> String {
        let t = &self.0;
        let mut text = if twelve_hour {
            format!("{}:{:02}", (t.wHour + 11) % 12 + 1, t.wMinute)
        } else {
            format!("{:02}:{:02}", t.wHour, t.wMinute)
        };
        if seconds {
            text.push_str(&format!(":{:02}", t.wSecond));
        }
        if twelve_hour {
            text.push_str(if t.wHour < 12 { " AM" } else { " PM" });
        }
        text
    }

    fn month(&self) -> &'static str {
        [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ][self.0.wMonth as usize - 1]
    }

    pub fn short_date(&self) -> String {
        format!("{} {}", &self.month()[..3], self.0.wDay)
    }

    pub fn long_date(&self) -> String {
        let weekday = [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ][self.0.wDayOfWeek as usize];
        format!(
            "{weekday}, {} {}, {}",
            self.month(),
            self.0.wDay,
            self.0.wYear
        )
    }

    /// Columns are Monday through Sunday.
    pub fn calendar(&self) -> (u16, u16, u16) {
        let t = &self.0;
        let offset = (t.wDayOfWeek + 35 - t.wDay) % 7;
        let leap = t.wYear.is_multiple_of(4)
            && (!t.wYear.is_multiple_of(100) || t.wYear.is_multiple_of(400));
        let days = match t.wMonth {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        (offset, days, t.wDay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_and_clock_at_leap_midnight_and_noon() {
        let mut clock = Clock(SYSTEMTIME {
            wYear: 2024,
            wMonth: 2,
            wDay: 29,
            wDayOfWeek: 4,
            wMinute: 5,
            wSecond: 4,
            ..Default::default()
        });
        assert_eq!(clock.calendar(), (3, 29, 29));
        assert_eq!(clock.long_date(), "Thursday, February 29, 2024");
        assert_eq!(clock.time(true, false), "12:05 AM");
        assert_eq!(clock.time(false, true), "00:05:04");
        clock.0.wHour = 12;
        assert_eq!(clock.time(true, true), "12:05:04 PM");
        clock.0.wYear = 2100;
        clock.0.wDay = 1;
        assert_eq!(clock.calendar().1, 28);
    }
}
