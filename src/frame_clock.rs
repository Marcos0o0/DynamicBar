use std::time::{Duration, Instant};
use windows::{
    Win32::{Foundation::*, System::Threading::*},
    core::{PCWSTR, Result},
};
const FRAME: Duration = Duration::from_nanos(16_666_667);

fn next_deadline(previous: Instant, now: Instant) -> Instant {
    let next = previous + FRAME;
    if next > now {
        next
    } else {
        // Retry soon after an overrun instead of throwing away another display interval.
        now + Duration::from_millis(1)
    }
}

pub struct FrameClock {
    handle: HANDLE,
    deadline: Option<Instant>,
}
impl FrameClock {
    pub fn new() -> Result<Self> {
        let handle = unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
            .or_else(|_| CreateWaitableTimerExW(None, PCWSTR::null(), 0, TIMER_ALL_ACCESS.0))?
        };
        Ok(Self {
            handle,
            deadline: None,
        })
    }
    pub fn handle(&self) -> Option<HANDLE> {
        self.deadline.map(|_| self.handle)
    }
    fn arm_at(&mut self, deadline: Instant) -> Result<()> {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let ticks = remaining
            .as_nanos()
            .div_ceil(100)
            .clamp(1, i64::MAX as u128) as i64;
        let due = -ticks;
        unsafe {
            SetWaitableTimer(self.handle, &due, 0, None, None, false)?;
        }
        self.deadline = Some(deadline);
        Ok(())
    }
    pub fn start(&mut self) -> Result<()> {
        self.arm_at(Instant::now() + FRAME)
    }
    pub fn advance(&mut self) -> Result<()> {
        if let Some(previous) = self.deadline {
            self.arm_at(next_deadline(previous, Instant::now()))?;
        }
        Ok(())
    }
    pub fn stop(&mut self) {
        self.deadline = None;
        let _ = unsafe { CancelWaitableTimer(self.handle) };
    }
}
impl Drop for FrameClock {
    fn drop(&mut self) {
        self.stop();
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

pub fn check() -> Result<()> {
    let mut clock = FrameClock::new()?;
    assert!(clock.handle().is_none());
    clock.start()?;
    assert_eq!(
        unsafe { WaitForSingleObject(clock.handle().unwrap(), 1000) },
        WAIT_OBJECT_0
    );
    clock.advance()?;
    assert!(clock.handle().is_some());
    clock.stop();
    assert!(clock.handle().is_none());
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rendering_time_does_not_accumulate_in_the_next_frame_deadline() {
        let start = Instant::now();
        assert_eq!(
            next_deadline(start, start + Duration::from_millis(8)),
            start + FRAME
        );
    }
    #[test]
    fn a_small_overrun_does_not_discard_an_entire_refresh_interval() {
        let start = Instant::now();
        let now = start + FRAME + Duration::from_millis(1);
        let next = next_deadline(start, now);
        assert!(
            next > now && next - now <= Duration::from_millis(1),
            "A slightly late render must not add a whole refresh interval"
        );
    }
    #[test]
    fn missed_frames_skip_forward_without_a_catch_up_burst() {
        let start = Instant::now();
        for lag in [17, 55, 500, 20_000] {
            let now = start + Duration::from_millis(lag);
            let next = next_deadline(start, now);
            assert!(next > now && next - now <= FRAME);
        }
    }
}
