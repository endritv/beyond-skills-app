use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
    time::{Duration, Instant},
};

use axum::http::StatusCode;
use uuid::Uuid;

use crate::ApiError;

const WINDOW: Duration = Duration::from_secs(60);
const MAX_REQUESTS: usize = 5;
const MAX_TRACKED_ACCOUNTS: usize = 4_096;

#[derive(Default)]
pub(super) struct CoachLimit {
    accounts: Mutex<HashMap<Uuid, AccountWindow>>,
}

#[derive(Default)]
struct AccountWindow {
    deadlines: VecDeque<Instant>,
    in_flight: bool,
}

pub(super) struct CoachPermit<'a> {
    limiter: &'a CoachLimit,
    owner: Uuid,
}

impl CoachLimit {
    pub fn acquire(&self, owner: Uuid) -> Result<CoachPermit<'_>, ApiError> {
        self.acquire_at(owner, Instant::now)
    }

    fn acquire_at(
        &self,
        owner: Uuid,
        clock: impl FnOnce() -> Instant,
    ) -> Result<CoachPermit<'_>, ApiError> {
        let mut accounts = self.accounts.lock().map_err(|_| ApiError::internal())?;
        let now = clock();
        accounts.retain(|_, account| {
            account.in_flight
                || account
                    .deadlines
                    .back()
                    .is_some_and(|deadline| *deadline > now)
        });
        if accounts.len() >= MAX_TRACKED_ACCOUNTS && !accounts.contains_key(&owner) {
            return Err(limited("The coach is busy. Try again in a minute."));
        }
        let account = accounts.entry(owner).or_default();
        if account.in_flight {
            return Err(limited(
                "This account already has a coach request in progress.",
            ));
        }
        while account
            .deadlines
            .front()
            .is_some_and(|deadline| *deadline <= now)
        {
            account.deadlines.pop_front();
        }
        if account.deadlines.len() >= MAX_REQUESTS {
            return Err(limited(
                "The coach allows five requests per minute per account.",
            ));
        }
        account.deadlines.push_back(now + WINDOW);
        account.in_flight = true;
        Ok(CoachPermit {
            limiter: self,
            owner,
        })
    }
}

impl Drop for CoachPermit<'_> {
    fn drop(&mut self) {
        if let Ok(mut accounts) = self.limiter.accounts.lock()
            && let Some(account) = accounts.get_mut(&self.owner)
        {
            account.in_flight = false;
        }
    }
}

fn limited(message: &str) -> ApiError {
    ApiError(StatusCode::TOO_MANY_REQUESTS, message.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_one_in_flight_and_five_per_minute_per_account() {
        let limiter = CoachLimit::default();
        let owner = Uuid::new_v4();
        let other = Uuid::new_v4();
        let now = Instant::now();
        let first = limiter.acquire_at(owner, || now).ok().unwrap();
        assert!(limiter.acquire_at(owner, || now).is_err());
        assert!(limiter.acquire_at(other, || now).is_ok());
        drop(first);
        for _ in 1..MAX_REQUESTS {
            assert!(limiter.acquire_at(owner, || now).is_ok());
        }
        assert!(
            limiter
                .acquire_at(owner, || now + WINDOW - Duration::from_secs(1))
                .is_err()
        );
        assert!(limiter.acquire_at(owner, || now + WINDOW).is_ok());
    }
}
