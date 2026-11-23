//! Statistics of the review log and of the log of Explain.

use rusqlite::params;

use super::{Clock, Error, Now, User};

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

/// The requests of Explain of each day of a span of days that ends today, and what they cost.
#[derive(Debug, Clone, PartialEq)]
pub struct ExplainDays {
    /// The number of the first day, as in [`ReviewDays`].
    pub first_day: i64,
    /// The number of the day of `now`.
    pub today: i64,
    /// The requests of each day, from the first day to today.
    pub requests: Vec<u32>,
    /// What the requests of each day cost, in US dollars. A request whose cost OpenRouter did
    /// not give counts nothing.
    pub costs: Vec<f64>,
}

/// The last `days` days to `now`, as the clock of the user, the first day, and today.
struct Span {
    clock: Clock,
    first_day: i64,
    today: i64,
}

impl Span {
    fn new(clock: Clock, now: Now, days: u32) -> Span {
        let today = clock.day(now.time);
        Span {
            clock,
            first_day: today - i64::from(days.max(1)) + 1,
            today,
        }
    }

    fn len(&self) -> usize {
        (self.today - self.first_day + 1) as usize
    }

    /// The times of the span, as the start of its first day and the start of the day after it.
    fn bounds(&self) -> [i64; 2] {
        [
            self.clock.start(self.first_day),
            self.clock.start(self.today + 1),
        ]
    }

    /// The place in the span of the day of `time`, if the span has it.
    fn index(&self, time: i64) -> Option<usize> {
        usize::try_from(self.clock.day(time) - self.first_day)
            .ok()
            .filter(|&i| i < self.len())
    }
}

impl User {
    /// The number of reviews of each of the last `days` days, today the last. A day starts at the
    /// rollover hour, so a review at 01:00 counts for the day before. Each answer is 1 review.
    pub fn review_days(&self, now: Now, days: u32) -> Result<ReviewDays, Error> {
        let span = Span::new(self.clock(now), now, days);
        let mut counts = vec![0; span.len()];
        let rows: Vec<(i64,)> = self.rows(
            "SELECT reviewed_at FROM review WHERE reviewed_at >= ?1 AND reviewed_at < ?2",
            span.bounds(),
        )?;
        for (time,) in rows {
            if let Some(i) = span.index(time) {
                counts[i] += 1;
            }
        }
        Ok(ReviewDays {
            first_day: span.first_day,
            today: span.today,
            counts,
        })
    }

    /// Logs a request of Explain to `model` at `time`, with what OpenRouter said it cost and
    /// used.
    pub fn log_explain_request(
        &self,
        time: i64,
        model: &str,
        cost: Option<f64>,
        prompt_tokens: Option<u32>,
        completion_tokens: Option<u32>,
    ) -> Result<(), Error> {
        self.conn.execute(
            "INSERT INTO explain_request
               (requested_at, model, cost, prompt_tokens, completion_tokens)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![time, model, cost, prompt_tokens, completion_tokens],
        )?;
        Ok(())
    }

    /// The requests of Explain of each of the last `days` days, today the last, and what they
    /// cost. Days start at the rollover hour, as in [`User::review_days`].
    pub fn explain_days(&self, now: Now, days: u32) -> Result<ExplainDays, Error> {
        let span = Span::new(self.clock(now), now, days);
        let mut requests = vec![0; span.len()];
        let mut costs = vec![0.0; span.len()];
        let rows: Vec<(i64, Option<f64>)> = self.rows(
            "SELECT requested_at, cost FROM explain_request
             WHERE requested_at >= ?1 AND requested_at < ?2",
            span.bounds(),
        )?;
        for (time, cost) in rows {
            if let Some(i) = span.index(time) {
                requests[i] += 1;
                costs[i] += cost.unwrap_or(0.0);
            }
        }
        Ok(ExplainDays {
            first_day: span.first_day,
            today: span.today,
            requests,
            costs,
        })
    }
}
