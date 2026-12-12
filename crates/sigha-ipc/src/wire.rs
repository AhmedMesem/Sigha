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
