//! Statistics of the review log.

use super::{Error, Now, User};

/// The number of reviews of each day of a span of days that ends today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewDays {
    /// The number of the first day: days since 1970-01-01, a day of the user's calendar. Its
    /// date in UTC is the user's date of the day.
    pub first_day: i64,
    /// The number of the day of `now`.
    pub today: i64,
    /// The reviews of each day, from the first day to today.
    pub counts: Vec<u32>,
}

impl User {
    /// The number of reviews of each of the last `days` days, today the last. A day starts at the
    /// rollover hour, so a review at 01:00 counts for the day before. Each answer is 1 review.
    pub fn review_days(&self, now: Now, days: u32) -> Result<ReviewDays, Error> {
        let clock = self.clock(now);
        let today = clock.day(now.time);
        let first_day = today - i64::from(days.max(1)) + 1;
        let mut counts = vec![0; (today - first_day + 1) as usize];
        let rows: Vec<(i64,)> = self.rows(
            "SELECT reviewed_at FROM review WHERE reviewed_at >= ?1 AND reviewed_at < ?2",
            [clock.start(first_day), clock.start(today + 1)],
        )?;
        for (time,) in rows {
            let day = clock.day(time);
            if let Some(count) = usize::try_from(day - first_day)
                .ok()
                .and_then(|i| counts.get_mut(i))
            {
                *count += 1;
            }
        }
        Ok(ReviewDays {
            first_day,
            today,
            counts,
        })
    }
}
