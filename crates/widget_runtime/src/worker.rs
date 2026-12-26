//! The window thread only uses bounded, nonblocking queues. A separate
//! supervisor can kill the reader even if the interpreter or its pipes stall.
use super::{Failure, MAX_LINE, Output, line};
use std::{
    io::{self, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::Duration,
};

pub struct Worker {
    requests: SyncSender<(bool, String)>,
    results: Receiver<Result<Output, Failure>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl Worker {
    pub fn start(body: String) -> io::Result<Self> {
        let (requests, queue) = mpsc::sync_channel(8);
        let (replies, results) = mpsc::sync_channel(8);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        thread::Builder::new()
            .name("widget-supervisor".into())
            .spawn(move || {
                if let Err(reason) = supervise(body, queue, &replies, &flag) {
                    let _ = replies.try_send(Err(reason));
                }
            })?;
        Ok(Self {
            requests,
            results,
            stop,
        })
    }
    pub fn submit(&self, input: String, gesture: bool) -> bool {
        input.len() < MAX_LINE
            && !input.contains('\n')
            && self.requests.try_send((gesture, input)).is_ok()
    }
    pub fn poll(&self) -> Option<Result<Output, Failure>> {
        match self.results.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(Failure::Stopped)),
        }
    }
}

struct Host(Child);
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn supervise(
    body: String,
    queue: Receiver<(bool, String)>,
    replies: &SyncSender<Result<Output, Failure>>,
    stop: &AtomicBool,
) -> Result<(), Failure> {
    let mut host = Host(
        Command::new(std::env::current_exe().map_err(|_| Failure::Stopped)?)
            .arg("--widget-host")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Failure::Stopped)?,
    );
    let mut input = host.0.stdin.take().unwrap();
    let mut output = BufReader::new(host.0.stdout.take().unwrap());
    let (send, incoming) = mpsc::sync_channel::<String>(1);
    let (out, receive) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("widget-pipe".into())
        .spawn(move || -> io::Result<()> {
            serde_json::to_writer(&mut input, &body)?;
            input.write_all(b"\n")?;
            for data in incoming {
                writeln!(input, "{data}")?;
                input.flush()?;
                let Some(reply) = line(&mut output)? else {
                    break;
                };
                let result: Result<Output, Failure> = serde_json::from_str(&reply)?;
                if out.send(result).is_err() {
                    break;
                }
            }
            Ok(())
        })
        .map_err(|_| Failure::Stopped)?;
    for (gesture, data) in queue {
        if stop.load(Ordering::Acquire) {
            break;
        }
        send.try_send(data).map_err(|_| Failure::Stopped)?;
        let mut value =
            receive
                .recv_timeout(Duration::from_millis(900))
                .map_err(|err| match err {
                    mpsc::RecvTimeoutError::Timeout => Failure::Timeout,
                    _ => Failure::Stopped,
                })??;
        if !value.valid() {
            return Err(Failure::Invalid);
        }
        // Only a real user gesture may request a desktop action.
        if !gesture {
            value.action = None;
        }
        if replies.try_send(Ok(value)).is_err() {
            return Err(Failure::Stopped);
        }
    }
    Ok(())
}
