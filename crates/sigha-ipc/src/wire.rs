//! One writer, shared by the threads that use it.
//!
//! A tool call runs on the serving thread while the pipe is still being read, so
//! an answer and a progress report can want the pipe at the same moment. The
//! wire is one mutex around the writer and nothing else: a message is written
//! whole, and a line is written whole, so two writers cannot interleave half a
//! line each and produce something that is not JSON.
//!
//! The refusal sink is a `Wire` too. It is the same kind of thing (a stream of
//! lines a person reads) and it needs the same guarantee.

use std::io::Write;
use std::sync::{Arc, Mutex};

use sigha_base::json::Value;

use crate::framing::Fault;

/// A writer two threads can share, one message at a time.
#[derive(Clone)]
pub struct Wire(Arc<Mutex<Box<dyn Write + Send>>>);

impl Wire {
    pub fn new(writer: impl Write + Send + 'static) -> Wire {
        Wire(Arc::new(Mutex::new(Box::new(writer))))
    }

    /// Write one message as one line and flush it.
    pub fn message(&self, message: &Value) -> Result<(), Fault> {
        let mut guard = self.lock()?;
        crate::framing::write_message(&mut *guard, message)
    }

    /// Write one line of text and flush it.
    pub fn line(&self, text: &str) -> Result<(), Fault> {
        let mut guard = self.lock()?;
        guard.write_all(text.as_bytes()).map_err(|e| Fault::Io(e.to_string()))?;
        guard.write_all(b"\n").map_err(|e| Fault::Io(e.to_string()))?;
        guard.flush().map_err(|e| Fault::Io(e.to_string()))
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Box<dyn Write + Send>>, Fault> {
        self.0.lock().map_err(|_| Fault::Io("the writer is poisoned".to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>);

    impl Write for Shared {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().map_err(|_| std::io::Error::other("poisoned"))?.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Shared {
        fn text(&self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }
    }

    #[test]
    fn two_threads_writing_at_once_never_interleave_a_line() {
        let shared = Shared::default();
        let wire = Wire::new(shared.clone());
        let mut threads = Vec::new();
        for n in 0..8 {
            let wire = wire.clone();
            threads.push(std::thread::spawn(move || {
                for i in 0..20 {
                    let message = Value::Obj(vec![
                        ("n".to_string(), Value::Num(n as f64)),
                        ("i".to_string(), Value::Num(i as f64)),
                    ]);
                    wire.message(&message).unwrap();
                }
            }));
        }
        for thread in threads {
            thread.join().unwrap();
        }
        let text = shared.text();
        assert_eq!(text.lines().count(), 160, "every write is one line");
        for line in text.lines() {
            let value = sigha_base::json::parse(line).unwrap_or_else(|e| panic!("a torn line: {e}: {line}"));
            assert!(value.get("n").is_some() && value.get("i").is_some());
        }
    }
}
