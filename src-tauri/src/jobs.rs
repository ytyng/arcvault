use std::sync::{Mutex, MutexGuard};

/// Archive jobs and the update share one lock: an update must not restart the app (or, on
/// Windows, let the installer kill it) while an archive is half written, and a job must not start
/// once the update has been allowed to go ahead.
struct State {
    running: usize,
    updating: bool,
}

static STATE: Mutex<State> = Mutex::new(State {
    running: 0,
    updating: false,
});

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Held for as long as a job runs.
#[must_use]
pub struct Job(());

impl Drop for Job {
    fn drop(&mut self) {
        let mut state = state();
        state.running = state.running.saturating_sub(1);
    }
}

pub const REFUSED_WHILE_UPDATING: &str =
    "An update is being installed. Try again after the app has restarted.";

pub fn start() -> Result<Job, &'static str> {
    let mut state = state();
    if state.updating {
        return Err(REFUSED_WHILE_UPDATING);
    }
    state.running += 1;
    Ok(Job(()))
}

/// Returns false while a job runs. After true, no job starts until `end_update`.
pub fn begin_update() -> bool {
    let mut state = state();
    if state.running > 0 {
        return false;
    }
    state.updating = true;
    true
}

pub fn end_update() {
    state().updating = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    // STATE is global, so the whole sequence lives in one test
    #[test]
    fn jobs_and_the_update_exclude_each_other() {
        let first = start().expect("no update yet");
        let second = start().expect("jobs may overlap");
        assert!(!begin_update(), "two jobs run");
        drop(first);
        assert!(!begin_update(), "one job still runs");
        drop(second);

        assert!(begin_update());
        assert_eq!(start().err(), Some(REFUSED_WHILE_UPDATING));
        end_update();

        let job = start().expect("the update has ended");
        drop(job);
        assert!(begin_update());
        end_update();
    }
}
