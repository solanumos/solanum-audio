use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use solanum_common::paths;

const TRIES: usize = 150;
const PAUSE: Duration = Duration::from_millis(10);
const ANSWER: Duration = Duration::from_secs(1);
const LONGEST: u64 = 64;
const TAKEN: &[u8] = b"taken\n";

pub struct Held {
    listener: UnixListener,
    waiting: Arc<Waiting>,
    _lock: File,
}

struct Count {
    waiting: usize,
    closed: bool,
}

pub struct Waiting(Mutex<Count>);

fn file(end: &str) -> PathBuf {
    let display = env::var("WAYLAND_DISPLAY").unwrap_or_default();
    let display = display.replace('/', "-");
    paths::runtime().join(format!("level-{display}.{end}"))
}

fn taken(line: &str) -> io::Result<()> {
    let mut stream = UnixStream::connect(file("socket"))?;
    stream.set_read_timeout(Some(ANSWER))?;
    stream.set_write_timeout(Some(ANSWER))?;
    writeln!(stream, "{line}")?;
    let mut answer = [0; TAKEN.len()];
    stream.read_exact(&mut answer)
}

fn alone() -> io::Result<Option<File>> {
    let path = file("lock");
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)?;
    let held = unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 };
    Ok(held.then_some(lock))
}

pub fn hand_over(line: &str) -> io::Result<Option<Held>> {
    for _ in 0..TRIES {
        if taken(line).is_ok() {
            return Ok(None);
        }
        if let Some(lock) = alone()? {
            let path = file("socket");
            match fs::remove_file(&path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
            return Ok(Some(Held {
                listener: UnixListener::bind(&path)?,
                waiting: Arc::new(Waiting(Mutex::new(Count {
                    waiting: 1,
                    closed: false,
                }))),
                _lock: lock,
            }));
        }
        thread::sleep(PAUSE);
    }
    Err(io::Error::from(io::ErrorKind::TimedOut))
}

impl Waiting {
    fn count(&self) -> MutexGuard<'_, Count> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn done(&self, count: usize) {
        let mut held = self.count();
        held.waiting = held.waiting.saturating_sub(count);
    }

    pub fn close(&self) -> bool {
        let mut held = self.count();
        if held.waiting > 0 {
            return false;
        }
        held.closed = true;
        let _ = fs::remove_file(file("socket"));
        true
    }
}

impl Held {
    pub fn waiting(&self) -> Arc<Waiting> {
        Arc::clone(&self.waiting)
    }

    pub fn listen(&self, take: impl Fn(&str) -> bool) {
        for stream in self.listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let _ = stream.set_read_timeout(Some(ANSWER));
            let mut line = String::new();
            let read = BufReader::new((&stream).take(LONGEST)).read_line(&mut line);
            if read.is_err() {
                continue;
            }
            let mut held = self.waiting.count();
            if held.closed {
                return;
            }
            if take(line.trim_end()) {
                held.waiting += 1;
                drop(held);
                let _ = stream.write_all(TAKEN);
            }
        }
    }
}
