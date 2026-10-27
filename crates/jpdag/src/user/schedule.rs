//! Scheduling: the next state of a card for each rating. FSRS-6 updates the memory of a card at
//! each review, the same day too. A new or forgotten card goes through steps of minutes, then
//! gets an interval of days from FSRS.

use fsrs::{FSRS, ItemState, MemoryState};
use serde::{Deserialize, Serialize};

use super::{Clock, Error, Settings};

/// The longest interval, in days: 100 years.
const MAX_INTERVAL: u32 = 36_500;

/// How well the user recalled a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rating {
    Again = 1,
    Hard = 2,
    Good = 3,
    Easy = 4,
}

impl Rating {
    pub const ALL: [Rating; 4] = [Rating::Again, Rating::Hard, Rating::Good, Rating::Easy];

    pub fn from_number(number: u32) -> Option<Rating> {
        Rating::ALL.into_iter().find(|r| *r as u32 == number)
    }
}

/// The state of a card that the user has seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// In its first steps, shown again the same day.
    Learning,
    /// With an interval of a day or more.
    Review,
    /// A review card that the user forgot, back in steps for the day.
    Relearning,
}

impl State {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            State::Learning => "learning",
            State::Review => "review",
            State::Relearning => "relearning",
        }
    }
}

/// What a review changes in a card.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub state: State,
    pub step: u32,
    pub stability: f64,
    pub difficulty: f64,
    pub due: i64,
    pub last_review: i64,
    pub reps: u32,
    pub lapses: u32,
}

/// The settings and the days that a schedule needs.
pub(super) struct Scheduler<'a> {
    pub fsrs: &'a FSRS,
    pub settings: &'a Settings,
    pub clock: Clock,
}

impl Scheduler<'_> {
    /// The memory of a card after a review with `rating` at `now`. `card` is `None` for a new
    /// card. `seed` chooses the fuzz of the interval, so that the same review gives the same
    /// interval each time.
    pub fn next(
        &self,
        card: Option<&Memory>,
        rating: Rating,
        now: i64,
        seed: u64,
    ) -> Result<Memory, Error> {
        let today = self.clock.day(now);
        let (memory, elapsed) = match card {
            Some(card) => (
                Some(MemoryState {
                    stability: card.stability as f32,
                    difficulty: card.difficulty as f32,
                }),
                u32::try_from(today - self.clock.day(card.last_review)).unwrap_or(0),
            ),
            None => (None, 0),
        };
        let next = self
            .fsrs
            .next_states(memory, self.settings.desired_retention, elapsed)?;
        let states = [&next.again, &next.hard, &next.good, &next.easy];
        let state = states[rating as usize - 1];
        let days = self.intervals(&states, card.map(|c| c.state), seed);

        let (reps, lapses) = card.map_or((0, 0), |c| (c.reps, c.lapses));
        let base = Memory {
            state: State::Review,
            step: 0,
            stability: f64::from(state.memory.stability),
            difficulty: f64::from(state.memory.difficulty),
            due: 0,
            last_review: now,
            reps: reps + 1,
            lapses,
        };
        let graduate = |days: u32| Memory {
            state: State::Review,
            step: 0,
            due: self.clock.start(today + i64::from(days)),
            ..base
        };
        let stay = |state: State, step: usize, delay: u32| Memory {
            state,
            step: step as u32,
            due: now + i64::from(delay),
            ..base
        };

        let in_steps = match card.map(|c| c.state) {
            None | Some(State::Learning) => Some((State::Learning, &self.settings.learning_steps)),
            Some(State::Relearning) => Some((State::Relearning, &self.settings.relearning_steps)),
            Some(State::Review) => None,
        };
        let memory = match in_steps {
            Some((state, steps)) if !steps.is_empty() => {
                let step = card.map_or(0, |c| c.step as usize).min(steps.len() - 1);
                match rating {
                    Rating::Again => stay(state, 0, steps[0]),
                    Rating::Hard => stay(state, step, hard_delay(steps, step)),
                    Rating::Good if step + 1 < steps.len() => {
                        stay(state, step + 1, steps[step + 1])
                    }
                    _ => graduate(days[rating as usize - 1]),
                }
            }
            Some(_) => graduate(days[rating as usize - 1]),
            None => match rating {
                Rating::Again => {
                    let steps = &self.settings.relearning_steps;
                    let lapsed = Memory {
                        lapses: lapses + 1,
                        ..base
                    };
                    match steps.first() {
                        Some(&delay) => Memory {
                            state: State::Relearning,
                            step: 0,
                            due: now + i64::from(delay),
                            ..lapsed
                        },
                        None => Memory {
                            due: self.clock.start(today + i64::from(days[0])),
                            ..lapsed
                        },
                    }
                }
                _ => graduate(days[rating as usize - 1]),
            },
        };
        Ok(memory)
    }

    /// The interval in days of each rating, with fuzz, and in order: Hard no longer than Good, and
    /// Easy longer than Good. For a review card, Good is also longer than Hard.
    fn intervals(&self, states: &[&ItemState; 4], state: Option<State>, seed: u64) -> [u32; 4] {
        let mut days = states.map(|s| fuzz(s.interval, seed));
        days[1] = days[1].min(days[2]);
        if state == Some(State::Review) {
            days[2] = days[2].max(days[1] + 1);
        }
        days[3] = days[3].max(days[2] + 1);
        days.map(|d| d.min(MAX_INTERVAL))
    }
}

/// The delay of Hard at the step `step`: between the first 2 steps for the first, 1.5 times the
/// step if there is 1 step, and the step again otherwise.
fn hard_delay(steps: &[u32], step: usize) -> u32 {
    match (step, steps) {
        (0, [first, second, ..]) => (first + second) / 2,
        (0, [only]) => (only.saturating_mul(3) / 2).min(only + 86_400),
        _ => steps[step],
    }
}

/// An interval of FSRS, in whole days, varied by a few percent so that the cards learned
/// together do not stay together. Intervals under 2.5 days do not vary. The variation grows by
/// 15% of the days from 2.5 to 7, 10% of the days from 7 to 20, and 5% of the days past 20.
fn fuzz(interval: f32, seed: u64) -> u32 {
    let interval = f64::from(interval).max(1.0);
    let rounded = interval.round().clamp(1.0, f64::from(MAX_INTERVAL)) as u32;
    if interval < 2.5 {
        return rounded;
    }
    let ranges = [
        (2.5, 7.0, 0.15),
        (7.0, 20.0, 0.1),
        (20.0, f64::INFINITY, 0.05),
    ];
    let delta: f64 = 1.0
        + ranges
            .iter()
            .map(|&(start, end, factor)| factor * (interval.min(end) - start).max(0.0))
            .sum::<f64>();
    let low = (interval - delta).round().max(2.0) as u32;
    let high = ((interval + delta).round() as u32).max(low);
    let unit = (seed >> 11) as f64 / (1u64 << 53) as f64;
    (low + (unit * f64::from(high - low + 1)) as u32).min(high)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::user::Now;

    const MINUTE: i64 = 60;
    /// 2026-10-26 12:00 in Japan.
    const NOON: i64 = 1_792_983_600;

    fn scheduler<'a>(fsrs: &'a FSRS, settings: &'a Settings) -> Scheduler<'a> {
        let now = Now {
            time: NOON,
            utc_offset: 9 * 3600,
        };
        Scheduler {
            fsrs,
            settings,
            clock: Clock::new(now, settings.rollover_hour),
        }
    }

    #[test]
    fn a_new_card_goes_through_the_learning_steps() {
        let (fsrs, settings) = (FSRS::default(), Settings::default());
        let s = scheduler(&fsrs, &settings);
        let first = s.next(None, Rating::Good, NOON, 0).unwrap();
        assert_eq!((first.state, first.step), (State::Learning, 1));
        assert_eq!(first.due, NOON + 10 * MINUTE);
        let again = s.next(Some(&first), Rating::Again, NOON + 600, 0).unwrap();
        assert_eq!((again.state, again.step), (State::Learning, 0));
        assert_eq!(again.due, NOON + 600 + MINUTE);
        // Hard on the first step waits between the first 2 steps.
        let hard = s.next(None, Rating::Hard, NOON, 0).unwrap();
        assert_eq!(hard.due, NOON + 330);
        // Good on the last step graduates to the start of a later day.
        let graduated = s.next(Some(&first), Rating::Good, NOON + 600, 0).unwrap();
        assert_eq!(graduated.state, State::Review);
        let day = s.clock.day(graduated.due);
        assert!(day > s.clock.day(NOON));
        assert_eq!(graduated.due, s.clock.start(day));
        assert_eq!(graduated.reps, 2);
    }

    #[test]
    fn easy_graduates_a_new_card_at_once() {
        let (fsrs, settings) = (FSRS::default(), Settings::default());
        let s = scheduler(&fsrs, &settings);
        let easy = s.next(None, Rating::Easy, NOON, 0).unwrap();
        assert_eq!(easy.state, State::Review);
        // FSRS-6 gives a new card 8.3 days on Easy.
        let days = s.clock.day(easy.due) - s.clock.day(NOON);
        assert!((6..=10).contains(&days), "{days}");
    }

    #[test]
    fn again_on_a_review_card_relearns_it_and_counts_a_lapse() {
        let (fsrs, settings) = (FSRS::default(), Settings::default());
        let s = scheduler(&fsrs, &settings);
        let review = Memory {
            state: State::Review,
            step: 0,
            stability: 20.0,
            difficulty: 5.0,
            due: NOON,
            last_review: NOON - 20 * DAY_SECONDS,
            reps: 5,
            lapses: 0,
        };
        let lapsed = s.next(Some(&review), Rating::Again, NOON, 0).unwrap();
        assert_eq!((lapsed.state, lapsed.lapses), (State::Relearning, 1));
        assert_eq!(lapsed.due, NOON + 10 * MINUTE);
        assert!(lapsed.stability < review.stability);
        let back = s.next(Some(&lapsed), Rating::Good, NOON + 600, 0).unwrap();
        assert_eq!((back.state, back.lapses), (State::Review, 1));
    }

    #[test]
    fn the_intervals_of_a_review_card_grow_with_the_rating() {
        let (fsrs, settings) = (FSRS::default(), Settings::default());
        let s = scheduler(&fsrs, &settings);
        let review = Memory {
            state: State::Review,
            step: 0,
            stability: 10.0,
            difficulty: 5.0,
            due: NOON,
            last_review: NOON - 10 * DAY_SECONDS,
            reps: 3,
            lapses: 0,
        };
        let days: Vec<i64> = [Rating::Hard, Rating::Good, Rating::Easy]
            .iter()
            .map(|&r| {
                let next = s.next(Some(&review), r, NOON, 7).unwrap();
                s.clock.day(next.due) - s.clock.day(NOON)
            })
            .collect();
        assert!(days[0] < days[1] && days[1] < days[2], "{days:?}");
    }

    const DAY_SECONDS: i64 = 86_400;

    #[test]
    fn fuzz_stays_in_its_range() {
        assert_eq!(fuzz(1.4, 0), 1);
        assert_eq!(fuzz(2.4, u64::MAX), 2);
        for seed in [0, 1 << 40, u64::MAX / 2, u64::MAX] {
            let days = fuzz(100.0, seed);
            // 1 + 0.15 * 4.5 + 0.1 * 13 + 0.05 * 80 = 6.975.
            assert!((93..=107).contains(&days), "{days}");
        }
        assert_ne!(fuzz(100.0, 0), fuzz(100.0, u64::MAX));
    }

    #[test]
    fn hard_waits_between_the_steps() {
        assert_eq!(hard_delay(&[60, 600], 0), 330);
        assert_eq!(hard_delay(&[60, 600], 1), 600);
        assert_eq!(hard_delay(&[600], 0), 900);
    }
}
