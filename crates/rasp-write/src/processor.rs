use std::time::Duration;

#[cfg(unix)]
#[must_use]
pub fn processor_time() -> Option<Duration> {
    let time = rustix::time::clock_gettime(rustix::time::ClockId::ProcessCPUTime);
    Duration::try_from(time).ok()
}

#[cfg(windows)]
#[must_use]
pub fn processor_time() -> Option<Duration> {
    const CYCLES_PER_NANOSECOND: u64 = 3;
    let cycles = winsafe::HPROCESS::GetCurrentProcess().QueryProcessCycleTime();
    cycles
        .ok()
        .map(|cycles| Duration::from_nanos(cycles.div_euclid(CYCLES_PER_NANOSECOND)))
}
