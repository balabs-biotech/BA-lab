//! Deterministic refresh scheduling for environmental observations.
//! A scheduler supplies the clock and persists successful completion separately.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RefreshScheduleError {
    InvalidInterval,
    InvalidTimestamp,
    ClockBeforeLastSuccess,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EnvironmentalRefreshSchedule {
    interval_seconds: u64,
}

impl EnvironmentalRefreshSchedule {
    pub fn new(interval_seconds: u64) -> Result<Self, RefreshScheduleError> {
        if interval_seconds == 0 || interval_seconds > i64::MAX as u64 {
            return Err(RefreshScheduleError::InvalidInterval);
        }
        Ok(Self { interval_seconds })
    }

    /// A missing successful refresh is due immediately. Failed attempts must
    /// not be supplied as successful refreshes by the caller.
    pub fn is_due(self, now: i64, last_success: Option<i64>) -> Result<bool, RefreshScheduleError> {
        if now < 0 || last_success.is_some_and(|last| last < 0) {
            return Err(RefreshScheduleError::InvalidTimestamp);
        }
        match last_success {
            None => Ok(true),
            Some(last) if now < last => Err(RefreshScheduleError::ClockBeforeLastSuccess),
            Some(last) => Ok((now - last) as u64 >= self.interval_seconds),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_is_due_only_after_success_interval() {
        let schedule = EnvironmentalRefreshSchedule::new(3600).unwrap();
        assert_eq!(schedule.is_due(100, None), Ok(true));
        assert_eq!(schedule.is_due(3699, Some(100)), Ok(false));
        assert_eq!(schedule.is_due(3700, Some(100)), Ok(true));
        assert_eq!(schedule.is_due(3701, Some(100)), Ok(true));
    }

    #[test]
    fn rejects_invalid_intervals_and_clock_values() {
        assert_eq!(
            EnvironmentalRefreshSchedule::new(0),
            Err(RefreshScheduleError::InvalidInterval)
        );
        assert_eq!(
            EnvironmentalRefreshSchedule::new(u64::MAX),
            Err(RefreshScheduleError::InvalidInterval)
        );
        let schedule = EnvironmentalRefreshSchedule::new(1).unwrap();
        assert_eq!(
            schedule.is_due(-1, None),
            Err(RefreshScheduleError::InvalidTimestamp)
        );
        assert_eq!(
            schedule.is_due(0, Some(-1)),
            Err(RefreshScheduleError::InvalidTimestamp)
        );
        assert_eq!(
            schedule.is_due(10, Some(11)),
            Err(RefreshScheduleError::ClockBeforeLastSuccess)
        );
        assert_eq!(schedule.is_due(i64::MAX, Some(0)), Ok(true));
    }
}
