// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use anyhow::{Context, Result, bail};
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

pub fn run(
    cmd: &mut Command,
    timeout: Duration,
    mut cancelled: impl FnMut() -> Result<bool>,
) -> Result<ExitStatus> {
    if cancelled()? {
        bail!("Cancelled before starting");
    }
    let mut process = launch(cmd)?;
    wait(&mut process, timeout, &mut cancelled)
}

pub fn capture(cmd: &mut Command, timeout: Duration, limit: u64) -> Result<Vec<u8>> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut process = launch(cmd)?;
    let pipe = process
        .child
        .stdout
        .take()
        .context("Cannot read process output")?;
    let reader = thread::spawn(move || {
        let mut out = Vec::new();
        pipe.take(limit + 1).read_to_end(&mut out)?;
        Ok::<_, std::io::Error>(out)
    });
    let status = wait(&mut process, timeout, &mut || Ok(false));
    drop(process);
    let out = reader
        .join()
        .map_err(|_| anyhow::anyhow!("Process reader failed"))??;
    anyhow::ensure!(status?.success(), "Process returned an error");
    anyhow::ensure!(
        out.len() as u64 <= limit,
        "Process output exceeded the limit"
    );
    Ok(out)
}

/// A process that keeps running in the background (a local server). It and its children stop when
/// this is dropped, and on Windows also when the app itself exits.
pub struct Service(OwnedProcess);

impl Service {
    pub fn spawn(cmd: &mut Command) -> Result<Self> {
        launch(cmd).map(Self)
    }

    pub fn running(&mut self) -> bool {
        matches!(self.0.child.try_wait(), Ok(None))
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        let _ = terminate(&mut self.0);
    }
}

struct OwnedProcess {
    child: Child,
    #[cfg(windows)]
    tree: windows::Job,
}

fn launch(cmd: &mut Command) -> Result<OwnedProcess> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
    }
    #[allow(unused_mut)]
    let mut child = cmd.spawn().context("Cannot start process")?;
    #[cfg(windows)]
    let tree = match windows::Job::attach(&child).and_then(|tree| {
        windows::resume_initial_thread(child.id())?;
        Ok(tree)
    }) {
        Ok(value) => value,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    Ok(OwnedProcess {
        child,
        #[cfg(windows)]
        tree,
    })
}

fn wait(
    process: &mut OwnedProcess,
    timeout: Duration,
    cancelled: &mut impl FnMut() -> Result<bool>,
) -> Result<ExitStatus> {
    let until = Instant::now() + timeout;
    loop {
        match process.child.try_wait() {
            Ok(Some(status)) => {
                #[cfg(windows)]
                if process.tree.is_empty()? {
                    return Ok(status);
                }
                #[cfg(not(windows))]
                return Ok(status);
            }
            Ok(None) => {}
            Err(error) => {
                terminate(process)?;
                return Err(error.into());
            }
        }
        let check = cancelled();
        if !matches!(check, Ok(false)) || Instant::now() >= until {
            terminate(process)?;
            if check? {
                bail!("Cancelled");
            }
            bail!("Process timed out");
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn terminate(process: &mut OwnedProcess) -> Result<()> {
    #[cfg(windows)]
    let deadline = {
        let deadline = Instant::now() + Duration::from_secs(5);
        process.tree.terminate(deadline)?;
        deadline
    };
    #[cfg(not(windows))]
    if process.child.try_wait()?.is_none() {
        process.child.kill()?;
    }
    process.child.wait()?;
    #[cfg(windows)]
    {
        while !process.tree.is_empty()? {
            anyhow::ensure!(
                Instant::now() < deadline,
                "Windows did not confirm process-tree exit"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }
    Ok(())
}

pub fn read_text(path: &Path, max_bytes: u64) -> Result<String> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(max_bytes + 1)
        .read_to_end(&mut bytes)?;
    anyhow::ensure!(
        bytes.len() as u64 <= max_bytes,
        "Process output is too large"
    );
    Ok(String::from_utf8(bytes)?)
}

pub fn create_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).with_context(|| format!("Cannot create {}", path.display()))
}

#[cfg(windows)]
mod windows {
    use anyhow::{Context, Result};
    use std::{
        io, mem,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::Child,
        ptr,
        time::Instant,
    };
    use windows_sys::Win32::{
        Foundation::{
            CloseHandle, ERROR_INVALID_PARAMETER, ERROR_MORE_DATA, HANDLE, INVALID_HANDLE_VALUE,
            WAIT_OBJECT_0, WAIT_TIMEOUT,
        },
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First,
                Thread32Next,
            },
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
                JOBOBJECT_BASIC_PROCESS_ID_LIST, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JobObjectBasicAccountingInformation, JobObjectBasicProcessIdList,
                JobObjectExtendedLimitInformation, QueryInformationJobObject,
                SetInformationJobObject, TerminateJobObject,
            },
            Threading::{
                OpenProcess, OpenThread, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
                ResumeThread, THREAD_SUSPEND_RESUME, WaitForSingleObject,
            },
        },
    };

    pub struct Job(HANDLE);

    pub fn resume_initial_thread(pid: u32) -> Result<()> {
        // CREATE_SUSPENDED ensures the process cannot start descendants before attachment.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error()).context("Read owned process threads");
        }
        let snapshot = Job(snapshot);
        let mut entry: THREADENTRY32 = unsafe { mem::zeroed() };
        entry.dwSize = mem::size_of::<THREADENTRY32>() as u32;
        let mut found = unsafe { Thread32First(snapshot.0, &mut entry) };
        while found != 0 && entry.th32OwnerProcessID != pid {
            found = unsafe { Thread32Next(snapshot.0, &mut entry) };
        }
        anyhow::ensure!(found != 0, "Suspended process has no initial thread");
        let thread = Job(unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) });
        if thread.0.is_null() || unsafe { ResumeThread(thread.0) } == u32::MAX {
            return Err(io::Error::last_os_error()).context("Resume owned process");
        }
        Ok(())
    }

    impl Job {
        pub fn attach(child: &Child) -> Result<Self> {
            let job = Self(unsafe { CreateJobObjectW(ptr::null(), ptr::null()) });
            if job.0.is_null() {
                return Err(io::Error::last_os_error()).context("Create process job object");
            }
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { mem::zeroed() };
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let configured = unsafe {
                SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    mem::size_of_val(&limits) as u32,
                )
            };
            if configured == 0 {
                return Err(io::Error::last_os_error()).context("Configure process job object");
            }
            if unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) } == 0 {
                return Err(io::Error::last_os_error())
                    .context("Attach owned process to job object");
            }
            Ok(job)
        }

        pub fn is_empty(&self) -> Result<bool> {
            let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { mem::zeroed() };
            let status = unsafe {
                QueryInformationJobObject(
                    self.0,
                    JobObjectBasicAccountingInformation,
                    (&mut info as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                    mem::size_of_val(&info) as u32,
                    ptr::null_mut(),
                )
            };
            if status == 0 {
                return Err(io::Error::last_os_error()).context("Read owned process accounting");
            }
            Ok(info.ActiveProcesses == 0)
        }

        fn process_ids(&self) -> Result<Vec<usize>> {
            const HEADER: usize = mem::offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList)
                / mem::size_of::<usize>();
            let mut buffer = vec![0_usize; HEADER + 16];
            loop {
                let list = buffer
                    .as_mut_ptr()
                    .cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>();
                let status = unsafe {
                    QueryInformationJobObject(
                        self.0,
                        JobObjectBasicProcessIdList,
                        list.cast(),
                        mem::size_of_val(buffer.as_slice()).try_into()?,
                        ptr::null_mut(),
                    )
                };
                if status == 0 {
                    let error = io::Error::last_os_error();
                    if error.raw_os_error() != Some(ERROR_MORE_DATA as i32) {
                        return Err(error).context("Read owned process IDs");
                    }
                }
                let assigned = unsafe { (*list).NumberOfAssignedProcesses as usize };
                let returned = unsafe { (*list).NumberOfProcessIdsInList as usize };
                if status != 0 && returned >= assigned {
                    return Ok(buffer[HEADER..HEADER + returned].to_vec());
                }
                buffer.resize((buffer.len() * 2).max(HEADER + assigned), 0);
            }
        }

        fn open_members(&self) -> Result<Vec<OwnedHandle>> {
            let mut members = Vec::new();
            for pid in self.process_ids()? {
                let raw = unsafe {
                    OpenProcess(
                        PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                        0,
                        pid.try_into()?,
                    )
                };
                if raw.is_null() {
                    let error = io::Error::last_os_error();
                    if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
                        continue; // The process already exited.
                    }
                    return Err(error).context("Open owned process");
                }
                let process = unsafe { OwnedHandle::from_raw_handle(raw) };
                let mut in_job = 0;
                if unsafe { IsProcessInJob(raw, self.0, &mut in_job) } == 0 {
                    return Err(io::Error::last_os_error())
                        .context("Check owned process membership");
                }
                if in_job != 0 {
                    members.push(process);
                }
            }
            Ok(members)
        }

        pub fn terminate(&self, deadline: Instant) -> Result<()> {
            // ActiveProcesses can reach zero before the terminated processes signal their handles.
            let members = self.open_members();
            if unsafe { TerminateJobObject(self.0, 1) } == 0 {
                return Err(io::Error::last_os_error()).context("Terminate owned process tree");
            }
            for process in members? {
                let remaining = deadline
                    .saturating_duration_since(Instant::now())
                    .as_millis();
                let timeout = u32::try_from(remaining).unwrap_or(u32::MAX - 1);
                match unsafe { WaitForSingleObject(process.as_raw_handle(), timeout) } {
                    WAIT_OBJECT_0 => {}
                    WAIT_TIMEOUT => anyhow::bail!("Windows did not confirm process-tree exit"),
                    _ => return Err(io::Error::last_os_error()).context("Wait for owned process"),
                }
            }
            Ok(())
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }
}
