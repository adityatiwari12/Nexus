use std::{
    io,
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::Duration,
};

use crate::{ProcessLimits, prepare_command};

/// Why a helper has to be replaced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoAnswer {
    /// It crashed, went over its limits, or sent nonsense.
    Ended,
    TimedOut,
}

/// A process of its own for work on untrusted data. It answers one request at
/// a time, and ends when this is dropped.
pub struct Helper<A> {
    child: Child,
    requests: ChildStdin,
    answers: Receiver<io::Result<A>>,
    /// Ends the process even if Nexus itself ends unexpectedly.
    _limits: ProcessLimits,
}

impl<A> Drop for Helper<A> {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl<A: Send + 'static> Helper<A> {
    /// The program has to wait for a request before it touches anything
    /// untrusted, because only then its limits are certain to be in place.
    /// `receive` has to check what it reads.
    pub fn start(
        program: &Path,
        argument: &str,
        background: bool,
        memory: usize,
        receive: fn(&mut ChildStdout) -> io::Result<A>,
    ) -> io::Result<Self> {
        let mut command = Command::new(program);
        command
            .arg(argument)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        prepare_command(&mut command, background);
        let mut child = command.spawn()?;
        let limits = match ProcessLimits::apply(&child, memory) {
            Ok(limits) => limits,
            Err(error) => {
                let _ = child.kill();
                return Err(error);
            }
        };
        let (Some(requests), Some(mut output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(io::ErrorKind::BrokenPipe.into());
        };
        let (sender, answers) = mpsc::channel();
        thread::Builder::new()
            .name("helper".into())
            .spawn(move || {
                loop {
                    let answer = receive(&mut output);
                    let ended = answer.is_err();
                    if sender.send(answer).is_err() || ended {
                        return;
                    }
                }
            })?;
        Ok(Self {
            child,
            requests,
            answers,
            _limits: limits,
        })
    }

    /// After a failure, drop the helper: a late answer would be taken for the
    /// next one.
    pub fn ask(
        &mut self,
        send: impl FnOnce(&mut ChildStdin) -> io::Result<()>,
        timeout: Duration,
    ) -> Result<A, NoAnswer> {
        let sent = send(&mut self.requests);
        match self.answers.recv_timeout(timeout) {
            Ok(Ok(answer)) if sent.is_ok() => Ok(answer),
            Ok(_) | Err(RecvTimeoutError::Disconnected) => Err(NoAnswer::Ended),
            Err(RecvTimeoutError::Timeout) => Err(NoAnswer::TimedOut),
        }
    }
}
