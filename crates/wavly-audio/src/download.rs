//! A file that is played while it arrives.

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;
use symphonia::core::io::MediaSource;

/// Longest wait for the next bytes. The downloader gives up earlier and says why.
const PATIENCE: Duration = Duration::from_secs(45);

#[derive(Default)]
struct State {
    data: Vec<u8>,
    failed: Option<String>,
}

pub struct Download {
    len: usize,
    state: Mutex<State>,
    news: Condvar,
}

impl Download {
    pub fn new(len: usize) -> Arc<Self> {
        let state = State { data: Vec::with_capacity(len), failed: None };
        Arc::new(Self { len, state: Mutex::new(state), news: Condvar::new() })
    }
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn push(&self, bytes: &[u8]) {
        self.lock().data.extend_from_slice(bytes);
        self.news.notify_all()
    }
    pub fn fail(&self, why: String) {
        self.lock().failed = Some(why);
        self.news.notify_all()
    }
    pub fn received(&self) -> usize {
        self.lock().data.len()
    }
    pub fn is_complete(&self) -> bool {
        self.received() >= self.len
    }
    /// Runs `f` on the whole file, if it is here.
    pub fn whole<T>(&self, f: impl FnOnce(&[u8]) -> T) -> Option<T> {
        let state = self.lock();
        (state.data.len() >= self.len).then(|| f(&state.data))
    }
    /// Waits until there is something at `pos`.
    fn at(&self, pos: usize) -> io::Result<MutexGuard<'_, State>> {
        let waiting = |s: &mut State| s.data.len() <= pos && s.failed.is_none();
        let (state, late) = self.news.wait_timeout_while(self.lock(), PATIENCE, waiting).unwrap_or_else(|e| e.into_inner());
        if state.data.len() > pos {
            return Ok(state);
        }
        let why = if late.timed_out() { "the download stalled".into() } else { state.failed.clone().unwrap_or_default() };
        Err(io::Error::other(why))
    }
    /// Seeking needs the index of every fragment, and those are spread over the file.
    pub fn wait_complete(&self) -> io::Result<()> {
        self.at(self.len.saturating_sub(1)).map(|_| ())
    }
    pub fn reader(self: &Arc<Self>) -> Reader {
        Reader { from: self.clone(), pos: 0 }
    }
}

pub struct Reader {
    from: Arc<Download>,
    pos: usize,
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.from.len || buf.is_empty() {
            return Ok(0);
        }
        let state = self.from.at(self.pos)?;
        let part = &state.data[self.pos..];
        let n = part.len().min(buf.len());
        buf[..n].copy_from_slice(&part[..n]);
        self.pos += n;
        Ok(n)
    }
}

impl Seek for Reader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let to = match to {
            SeekFrom::Start(n) => i64::try_from(n).ok(),
            SeekFrom::Current(n) => (self.pos as i64).checked_add(n),
            SeekFrom::End(n) => (self.from.len as i64).checked_add(n),
        };
        self.pos = to.and_then(|n| usize::try_from(n).ok()).ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos as u64)
    }
}

impl MediaSource for Reader {
    /// While it arrives the file is a stream: the demuxer would otherwise read ahead to its end.
    fn is_seekable(&self) -> bool {
        self.from.is_complete()
    }
    fn byte_len(&self) -> Option<u64> {
        Some(self.from.len as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_wait_for_bytes_and_report_a_failure() {
        let file = Download::new(6);
        let mut reader = file.reader();
        let writer = file.clone();
        std::thread::spawn(move || {
            for part in [&b"ab"[..], b"cd"] {
                std::thread::sleep(Duration::from_millis(20));
                writer.push(part)
            }
            writer.fail("offline".into())
        });
        let mut got = [0; 4];
        reader.read_exact(&mut got).unwrap();
        assert_eq!((&got, reader.is_seekable()), (b"abcd", false));
        assert_eq!(reader.read(&mut got).unwrap_err().to_string(), "offline");
        assert!(file.wait_complete().is_err() && file.whole(|_| ()).is_none());
        file.push(b"ef");
        assert_eq!((reader.read(&mut got).unwrap(), reader.read(&mut got).unwrap()), (2, 0));
        assert_eq!(file.whole(<[u8]>::len), Some(6));
    }
}
