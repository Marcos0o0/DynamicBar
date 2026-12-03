use windows::{
    Win32::{
        Foundation::{E_FAIL, FILETIME},
        System::{
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::GetSystemTimes,
        },
    },
    core::{Error, Result},
};

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub cpu_percent: Option<f32>,
    pub memory_percent: u32,
    pub memory_used_bytes: u64,
    pub memory_total_bytes: u64,
}

#[derive(Clone, Copy, Debug)]
struct Counters {
    idle: u64,
    kernel: u64,
    user: u64,
}

#[derive(Default)]
pub struct Sampler {
    previous: Option<Counters>,
}

impl Sampler {
    pub fn sample(&mut self) -> Result<Sample> {
        let mut memory = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        let (mut idle, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        unsafe {
            GlobalMemoryStatusEx(&mut memory)?;
            GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user))?;
        }
        if memory.ullTotalPhys == 0
            || memory.ullAvailPhys > memory.ullTotalPhys
            || memory.dwMemoryLoad > 100
        {
            return Err(Error::new(E_FAIL, "La medida de memoria no es válida"));
        }
        let value =
            |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
        let current = Counters {
            idle: value(idle),
            kernel: value(kernel),
            user: value(user),
        };
        if self.previous.is_some_and(|previous| {
            current.idle < previous.idle
                || current.kernel < previous.kernel
                || current.user < previous.user
        }) {
            // A reset needs a fresh baseline before another percentage can be measured.
            self.previous = Some(current);
            return Err(Error::new(
                E_FAIL,
                "Los contadores de CPU se han reiniciado",
            ));
        }
        let cpu_percent = self
            .previous
            .and_then(|previous| cpu_percent(previous, current));
        self.previous = Some(current);
        Ok(Sample {
            cpu_percent,
            memory_percent: memory.dwMemoryLoad,
            memory_used_bytes: memory.ullTotalPhys - memory.ullAvailPhys,
            memory_total_bytes: memory.ullTotalPhys,
        })
    }
}

fn cpu_percent(previous: Counters, current: Counters) -> Option<f32> {
    let idle = u128::from(current.idle.checked_sub(previous.idle)?);
    let kernel = u128::from(current.kernel.checked_sub(previous.kernel)?);
    let user = u128::from(current.user.checked_sub(previous.user)?);
    let total = kernel + user;
    (total > 0).then(|| {
        (100.0 * total.saturating_sub(idle) as f64 / total as f64).clamp(0.0, 100.0) as f32
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counters(idle: u64, kernel: u64, user: u64) -> Counters {
        Counters { idle, kernel, user }
    }

    #[test]
    fn cpu_uses_kernel_including_idle_and_user_deltas() {
        assert_eq!(
            cpu_percent(counters(30, 50, 20), counters(50, 100, 50)),
            Some(75.0)
        );
    }

    #[test]
    fn cpu_rejects_counter_rollback_and_zero_interval() {
        let previous = counters(10, 20, 30);
        for current in [
            counters(9, 40, 50),
            counters(15, 19, 50),
            counters(15, 40, 29),
            previous,
        ] {
            assert_eq!(cpu_percent(previous, current), None);
        }
    }

    #[test]
    fn cpu_clamps_idle_above_total() {
        assert_eq!(
            cpu_percent(counters(0, 0, 0), counters(80, 20, 20)),
            Some(0.0)
        );
        assert_eq!(
            cpu_percent(counters(0, 0, 0), counters(0, 20, 20)),
            Some(100.0)
        );
    }

    #[test]
    fn cpu_sum_does_not_overflow() {
        assert_eq!(
            cpu_percent(counters(0, 0, 0), counters(u64::MAX, u64::MAX, u64::MAX)),
            Some(50.0)
        );
    }
}
