//! How busy the computer is, and how much of that is Nexus.
#![expect(unsafe_code, reason = "Windows performance API")]

use std::{
    collections::HashMap,
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process,
    time::{Duration, Instant},
};

use windows::Win32::{
    Foundation::{FILETIME, HANDLE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2},
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::{
            GetProcessTimes, GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
};

/// Readings further apart say little about now.
const MAX_AGE: Duration = Duration::from_secs(5);

/// Shares of the processor go from 0 to 100, over all cores.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Usage {
    /// Needs two readings, so the first has none.
    pub processor: Option<f64>,
    pub memory_used: u64,
    pub memory_total: u64,
    /// Of this program and every process it started.
    pub own_processor: Option<f64>,
    /// Memory that no other program shares, as Task Manager counts it.
    pub own_memory: Option<u64>,
}

/// Processor time, in units of 100 ns.
struct Reading {
    at: Instant,
    /// Of all cores together, busy or not.
    total: u64,
    idle: u64,
    own: HashMap<Identity, u64>,
}

/// Windows uses the numbers of ended processes again.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Identity {
    id: u32,
    created: u64,
}

struct Process {
    identity: Identity,
    processor: u64,
    memory: Option<u64>,
}

/// Measures from one reading to the next. Does nothing in between.
#[derive(Default)]
pub struct UsageMeter {
    last: Option<Reading>,
}

impl UsageMeter {
    pub fn read(&mut self) -> io::Result<Usage> {
        let (memory_total, memory_free) = memory()?;
        let (total, idle) = system_times()?;
        let own = own_processes(process::id())?;
        let reading = Reading {
            at: Instant::now(),
            total,
            idle,
            own: own.iter().map(|p| (p.identity, p.processor)).collect(),
        };
        let last = self
            .last
            .take()
            .filter(|last| last.at.elapsed() <= MAX_AGE && total > last.total);
        let share = |busy: u64, last: &Reading| {
            (busy as f64 * 100.0 / (total - last.total) as f64).clamp(0.0, 100.0)
        };
        let processor = last.as_ref().map(|last| {
            let passed = total - last.total;
            share(passed.saturating_sub(idle.saturating_sub(last.idle)), last)
        });
        let own_processor = last.as_ref().map(|last| {
            // All the time of a process that is new since the last reading.
            let spent = |(identity, time): (&Identity, &u64)| {
                time.saturating_sub(last.own.get(identity).copied().unwrap_or(0))
            };
            share(reading.own.iter().map(spent).sum(), last)
        });
        self.last = Some(reading);
        Ok(Usage {
            processor,
            memory_used: memory_total.saturating_sub(memory_free),
            memory_total,
            own_processor,
            own_memory: own.iter().map(|process| process.memory).sum(),
        })
    }
}

fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

/// Bytes in total and available.
fn memory() -> io::Result<(u64, u64)> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure states its own size.
    unsafe { GlobalMemoryStatusEx(&mut status) }?;
    Ok((status.ullTotalPhys, status.ullAvailPhys))
}

/// Time of all cores, and how much of it they were idle.
fn system_times() -> io::Result<(u64, u64)> {
    let (mut idle, mut kernel, mut user) = Default::default();
    // SAFETY: the three times are written before the call returns.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }?;
    // Time in the kernel includes the time without work.
    Ok((ticks(kernel) + ticks(user), ticks(idle)))
}

/// A process and all it started, directly or not.
fn own_processes(root: u32) -> io::Result<Vec<Process>> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for (id, parent) in all_processes()? {
        children.entry(parent).or_default().push(id);
    }
    let mut found: Vec<Process> = open(root).into_iter().collect();
    let mut next = 0;
    while let Some(Identity { id, created }) = found.get(next).map(|process| process.identity) {
        next += 1;
        // Each process is some other's child once, so this ends.
        for child in children.remove(&id).unwrap_or_default() {
            // An older "child" was started by an earlier process of that number.
            found.extend(open(child).filter(|child| child.identity.created >= created));
        }
    }
    Ok(found)
}

/// The numbers of all processes and of those that started them.
fn all_processes() -> io::Result<Vec<(u32, u32)>> {
    // SAFETY: takes no pointers, and the new handle is owned from here on.
    let snapshot = unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        OwnedHandle::from_raw_handle(snapshot.0)
    };
    let handle = HANDLE(snapshot.as_raw_handle());
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = Vec::new();
    // SAFETY: the handle is open, and the structure states its own size.
    let mut more = unsafe { Process32FirstW(handle, &mut entry) }.is_ok();
    while more {
        found.push((entry.th32ProcessID, entry.th32ParentProcessID));
        // SAFETY: as above.
        more = unsafe { Process32NextW(handle, &mut entry) }.is_ok();
    }
    Ok(found)
}

/// Nothing if the process has ended.
fn open(id: u32) -> Option<Process> {
    // SAFETY: takes no pointers, and the new handle is owned from here on.
    let process = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        OwnedHandle::from_raw_handle(process.0)
    };
    let handle = HANDLE(process.as_raw_handle());
    let (mut created, mut ended, mut kernel, mut user) = Default::default();
    // SAFETY: the handle is open, and the times are written before it returns.
    unsafe { GetProcessTimes(handle, &mut created, &mut ended, &mut kernel, &mut user) }.ok()?;
    if ticks(ended) != 0 {
        return None;
    }
    let mut memory = PROCESS_MEMORY_COUNTERS_EX2::default();
    let size = size_of_val(&memory) as u32;
    // SAFETY: the structure starts like the one named in the signature, and
    // its real size is given. Windows before 10 22H2 refuses that size.
    let known = unsafe { GetProcessMemoryInfo(handle, (&raw mut memory).cast(), size) }.is_ok();
    Some(Process {
        identity: Identity {
            id,
            created: ticks(created),
        },
        processor: ticks(kernel) + ticks(user),
        memory: known.then_some(memory.PrivateWorkingSetSize as u64),
    })
}

#[cfg(test)]
mod tests {
    use std::{
        hint,
        process::{Command, Stdio},
        thread,
    };

    use super::*;

    #[test]
    fn measures_between_two_readings() {
        let mut meter = UsageMeter::default();
        let first = meter.read().expect("Windows tells");
        assert_eq!((first.processor, first.own_processor), (None, None));
        assert!(first.memory_used > 0 && first.memory_used < first.memory_total);
        assert!(first.own_memory.is_some_and(|own| own < first.memory_used));

        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(300) {
            hint::spin_loop();
        }
        let second = meter.read().expect("Windows tells");

        // One busy core out of all of them, unless other programs got in.
        let cores = thread::available_parallelism().map_or(1, usize::from) as f64;
        let own = second.own_processor.expect("there was a reading before");
        assert!(own > 20.0 / cores, "{own}");
        let all = second.processor.expect("there was a reading before");
        assert!(all > 0.0 && all <= 100.0, "{all}");
    }

    #[test]
    fn does_not_average_over_a_pause() {
        let mut meter = UsageMeter::default();
        meter.read().expect("Windows tells");
        if let Some(last) = &mut meter.last {
            last.at -= MAX_AGE * 2;
        }
        assert_eq!(meter.read().expect("Windows tells").processor, None);
    }

    #[test]
    fn counts_processes_started_by_started_processes() {
        // cmd waits for ping, which takes about three seconds.
        let mut child = Command::new("cmd")
            .args(["/c", "ping", "-n", "4", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .expect("cmd starts");
        let below = || own_processes(child.id()).expect("Windows tells").len();
        let start = Instant::now();
        while below() < 2 && start.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(20));
        }
        let (tree, own) = (
            below(),
            own_processes(process::id()).expect("Windows tells"),
        );
        let _ = child.wait();

        assert!(tree >= 2, "{tree}");
        assert!(own.iter().any(|process| process.identity.id == child.id()));
        assert!(own_processes(child.id()).expect("Windows tells").is_empty());
    }
}
