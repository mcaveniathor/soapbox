//! Fixed-tick construction and production. Games own costs, refunds and placement.
use super::TimedAction;
use std::collections::VecDeque;

/// Work delivered in one fixed tick by each eligible participant.
/// Pass each contributor once. No participants pauses the action.
pub fn contribute<T: TimedAction>(state: &mut T, rates: impl IntoIterator<Item = u32>) -> Option<T::Action> {
    let (action, left) = state.action()?;
    let work = rates.into_iter().fold(0u32, u32::saturating_add);
    if work == 0 {
        return None;
    }
    if left <= work {
        state.set_action(None);
        Some(action)
    } else {
        state.set_action(Some((action, left - work)));
        None
    }
}

/// One site or production job. Reserve ingredients before adding a job.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(any(feature = "multiplayer", feature = "save-games"), derive(serde::Serialize, serde::Deserialize))]
pub struct WorkOrder<T> {
    /// What to produce or where to build.
    pub output: T,
    /// Total work required.
    pub duration: u32,
    /// Work still outstanding. At zero the output awaits collection.
    pub remaining: u32,
}

/// A bounded first-in, first-out line. A blocked output stalls the line.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(any(feature = "multiplayer", feature = "save-games"), derive(serde::Serialize, serde::Deserialize))]
pub struct ProductionQueue<T> {
    capacity: usize,
    jobs: VecDeque<WorkOrder<T>>,
}
impl<T> ProductionQueue<T> {
    /// Limit the number of pending jobs, including the active one.
    pub fn new(capacity: usize) -> Self {
        Self { capacity, jobs: VecDeque::new() }
    }
    /// Maximum number of jobs, including the active one.
    pub fn capacity(&self) -> usize {
        self.capacity
    }
    /// Inspect reservations in execution order.
    pub fn jobs(&self) -> impl ExactSizeIterator<Item = &WorkOrder<T>> + Clone {
        self.jobs.iter()
    }
    /// Reject a full queue or zero duration, returning the unreserved output.
    pub fn enqueue(&mut self, output: T, duration: u32) -> Result<(), T> {
        if duration == 0 || self.jobs.len() >= self.capacity {
            return Err(output);
        }
        self.jobs.push_back(WorkOrder { output, duration, remaining: duration });
        Ok(())
    }
    /// Remove a reservation so the game can refund it.
    pub fn cancel(&mut self, index: usize) -> Option<T> {
        self.jobs.remove(index).map(|j| j.output)
    }
    /// Apply work to the front job. Return a completed output once it fits.
    /// Unused work does not carry over.
    pub fn advance(&mut self, work: u32, fits: impl FnOnce(&T) -> bool) -> Option<T> {
        let job = self.jobs.front_mut()?;
        job.remaining = job.remaining.saturating_sub(work);
        if job.remaining == 0 && fits(&job.output) { self.cancel(0) } else { None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocked_output_waits_and_reservations_can_be_refunded() {
        let mut q = ProductionQueue::new(2);
        q.enqueue(1, 2).unwrap();
        q.enqueue(2, 1).unwrap();
        assert_eq!(q.enqueue(3, 1), Err(3));
        assert_eq!(q.advance(2, |_| false), None);
        assert_eq!(q.cancel(1), Some(2));
        assert_eq!(q.advance(0, |_| true), Some(1));
        assert_eq!(q.advance(1, |_| true), None);
    }
}
