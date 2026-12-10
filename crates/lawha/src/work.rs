use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};

use fileconv::Args;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Progress {
    
    Unknown,
    
    Fraction(f32),
}

impl Progress {
    pub fn fraction(&self) -> Option<f32> {
        match self {
            Progress::Fraction(f) => Some(f.clamp(0.0, 1.0)),
            Progress::Unknown => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Waiting,
    Running(Progress),
    
    Done(String),
    
    Failed(fileconv::Refusal),
    
    Cancelled,
}

impl State {
    pub fn is_finished(&self) -> bool {
        matches!(self, State::Done(_) | State::Failed(_) | State::Cancelled)
    }
}

pub struct Job {
    pub id: u64,
    pub input: PathBuf,
    pub target: PathBuf,
    
    pub args: Args,
    pub state: State,
}

impl Job {
    
    pub fn name(&self) -> String {
        self.input
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.input.to_string_lossy().into_owned())
    }
}

#[derive(Clone, Debug)]
pub enum Event {
    Started(u64),
    Finished(u64, State),
}

pub struct Queue {
    jobs: Mutex<Vec<Job>>,
    next_id: AtomicU64,
    
    repairs: Mutex<std::collections::HashMap<u64, fileconv::RepairNote>>,
    
    warnings: Mutex<std::collections::HashMap<u64, Vec<fileconv::formats::warn::Warning>>>,
    
    reserved: Mutex<std::collections::HashSet<PathBuf>>,
    
    wake: Mutex<Option<std::sync::Arc<crate::wake::Waker>>>,
}

impl Default for Queue {
    fn default() -> Self {
        Queue {
            jobs: Mutex::new(Vec::new()),
            repairs: Mutex::new(std::collections::HashMap::new()),
            warnings: Mutex::new(std::collections::HashMap::new()),
            reserved: Mutex::new(std::collections::HashSet::new()),
            wake: Mutex::new(None),
            next_id: AtomicU64::new(1),
        }
    }
}

impl Queue {
    pub fn new() -> Arc<Queue> {
        Arc::new(Queue::default())
    }

    pub fn add(&self, input: impl Into<PathBuf>, target: impl Into<PathBuf>) -> Option<u64> {
        self.add_with(input, target, Args::default())
    }

    pub fn add_with(&self, input: impl Into<PathBuf>, target: impl Into<PathBuf>, mut args: Args) -> Option<u64> {
        let input = input.into();
        let target = self.reserve(&target.into())?;
        args.input = input.to_string_lossy().into_owned();
        args.target = target.to_string_lossy().into_owned();
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        jobs.push(Job {
            id,
            input,
            target,
            args,
            state: State::Waiting,
        });
        Some(id)
    }

    pub fn reserve(&self, want: &std::path::Path) -> Option<PathBuf> {
        
        let got = fileconv::util::Names::process()
            .reserve_among(&want.to_string_lossy(), 10_001)
            .ok()?;
        let cand = PathBuf::from(got);
        self.reserved.lock().unwrap_or_else(|e| e.into_inner()).insert(cand.clone());
        Some(cand)
    }

    pub fn state(&self, id: u64) -> Option<State> {
        let jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        jobs.iter().find(|j| j.id == id).map(|j| j.state.clone())
    }

    pub fn warnings(&self, id: u64) -> Vec<fileconv::formats::warn::Warning> {
        self.warnings.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned().unwrap_or_default()
    }

    pub fn repair(&self, id: u64) -> Option<fileconv::RepairNote> {
        self.repairs.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned()
    }

    /// The file this job writes, as the queue settled on it.
    ///
    /// A job asks for a name and the queue may hand it another one when the
    /// first is taken. This is the name that gets written, so it is the only
    /// one worth showing: the name asked for may point at somebody else's
    /// file, and the name built by swapping the extension on the input may
    /// point at nothing.
    pub fn output(&self, id: u64) -> Option<PathBuf> {
        let jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        jobs.iter()
            .find(|j| j.id == id)
            .map(|j| j.target.clone())
            .filter(|p| !p.as_os_str().is_empty())
    }

    pub fn len(&self) -> usize {
        self.jobs.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn cancel(&self, id: u64) -> bool {
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        match jobs.iter_mut().find(|j| j.id == id) {
            Some(j) if j.state == State::Waiting => {
                j.state = State::Cancelled;
                true
            }
            _ => false,
        }
    }

    pub fn cancel_all(&self) -> usize {
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        let mut n = 0;
        for j in jobs.iter_mut() {
            if j.state == State::Waiting {
                j.state = State::Cancelled;
                n += 1;
            }
        }
        n
    }

    fn take_next(&self) -> Option<(u64, Args)> {
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        let job = jobs.iter_mut().find(|j| j.state == State::Waiting)?;
        job.state = State::Running(Progress::Unknown);
        Some((job.id, job.args.clone()))
    }

    fn finish(&self, id: u64, state: State) {
        let released = match &state {
            
            State::Failed(_) | State::Cancelled => true,
            
            State::Done(_) => true,
            _ => false,
        };
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(j) = jobs.iter_mut().find(|j| j.id == id) {
            j.state = state;
            if released {
                if let Ok(mut taken) = self.reserved.lock() {
                    taken.remove(&j.target);
                }
                
                fileconv::util::Names::process().release(&j.target.to_string_lossy());
            }
        }
    }

    pub fn run(self: &Arc<Self>, workers: usize, on_event: impl Fn(Event) + Send + Sync + 'static) {
        self.run_using(workers, fileconv::convert_detailed, on_event)
    }

    fn run_using(
        self: &Arc<Self>,
        workers: usize,
        convert: fn(&Args) -> Result<fileconv::Outcome, fileconv::Refusal>,
        on_event: impl Fn(Event) + Send + Sync + 'static,
    ) {
        let workers = workers.max(1);
        let report = Arc::new(on_event);
        let mut handles = Vec::new();
        for _ in 0..workers {
            let q = Arc::clone(self);
            let report = Arc::clone(&report);
            handles.push(std::thread::spawn(move || loop {
                let Some((id, args)) = q.take_next() else { break };
                report(Event::Started(id));
                
                fileconv::util::hold_name(&args.target);
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| convert(&args)))
                    .unwrap_or_else(|_| {
                        let kind = fileconv::RefusalKind::ConverterStopped { path: args.input.clone() };
                        let text = crate::strings::refusal_words(
                            crate::strings::Lang::En,
                            &kind,
                        );
                        Err(fileconv::Refusal::new(kind, text))
                    });
                fileconv::util::release_name(&args.target);
                let state = match result {
                    Ok(o) => {
                        if !o.warnings.is_empty() {
                            q.warnings.lock().unwrap_or_else(|e| e.into_inner()).insert(id, o.warnings.clone());
                        }
                        if let Some(r) = o.repaired {
                            q.repairs.lock().unwrap_or_else(|e| e.into_inner()).insert(id, r);
                        }
                        State::Done(o.line)
                    }
                    Err(why) => State::Failed(why),
                };
                q.finish(id, state.clone());
                report(Event::Finished(id, state));
            }));
        }
        for h in handles {
            let _ = h.join();
        }
    }

    pub fn spawn(self: &Arc<Self>, workers: usize) -> Receiver<Event> {
        let (tx, rx) = channel::<Event>();
        let tx = Mutex::new(tx);
        let q = Arc::clone(self);
        
        let woken = Arc::clone(self);
        std::thread::spawn(move || {
            q.run(workers, move |e| {
                if let Ok(send) = tx.lock() {
                    let _ = send.send(e);
                }
                if let Ok(w) = woken.wake.lock()
                    && let Some(w) = w.as_ref() {
                        w.wake();
                    }
            });
        });
        rx
    }

    pub fn set_waker(&self, w: std::sync::Arc<crate::wake::Waker>) {
        if let Ok(mut slot) = self.wake.lock() {
            *slot = Some(w);
        }
    }
}

pub fn convert_one(input: impl Into<PathBuf>, target: impl Into<PathBuf>, mut args: Args) -> State {
    let input = input.into();
    let target = target.into();
    args.input = input.to_string_lossy().into_owned();
    args.target = target.to_string_lossy().into_owned();
    match fileconv::convert(&args) {
        Ok(line) => State::Done(line),
        Err(why) => State::Failed(fileconv::Refusal::from(why)),
    }
}

#[cfg(test)]
mod output_tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sigha-output-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_job_that_has_an_output_hands_back_the_name_the_queue_reserved() {
        let dir = scratch("reserved");
        let input = dir.join("report.txt");
        std::fs::write(&input, b"hello").unwrap();
        // somebody else's file already sits on the name the job asks for
        let want = dir.join("report.pdf");
        std::fs::write(&want, b"taken").unwrap();

        let q = Queue::new();
        let a = q.add_with(&input, &want, Args::default()).unwrap();
        let b = q.add_with(&input, &want, Args::default()).unwrap();

        let out_a = q.output(a).expect("a job that has an output must hand it back");
        let out_b = q.output(b).expect("a job that has an output must hand it back");

        assert_ne!(out_a, want, "the name asked for was taken, so it is not the output");
        assert_ne!(out_b, want, "the name asked for was taken, so it is not the output");
        assert_ne!(out_a, out_b, "two jobs must never be told they write one file");
        assert_eq!(out_a.extension().unwrap(), "pdf");
        assert_eq!(out_b.extension().unwrap(), "pdf");
        let stem = out_a.file_stem().unwrap().to_string_lossy().into_owned();
        assert!(
            stem.starts_with("report"),
            "the reserved name keeps the stem it was asked for, got {stem}"
        );
    }

    #[test]
    fn a_job_with_no_output_hands_back_nothing() {
        let q = Queue::new();
        assert!(q.output(404).is_none(), "an id no job has cannot have an output");

        // a job that never got a name has no output either
        q.jobs.lock().unwrap().push(Job {
            id: 77,
            input: PathBuf::from("/tmp/nothing.txt"),
            target: PathBuf::new(),
            args: Args::default(),
            state: State::Waiting,
        });
        assert!(q.output(77).is_none(), "an empty path is not an output");
    }

    #[test]
    fn a_finished_job_still_hands_back_what_it_wrote() {
        let q = Queue::new();
        let wrote = PathBuf::from("/tmp/out/report-2.pdf");
        q.jobs.lock().unwrap().push(Job {
            id: 91,
            input: PathBuf::from("/tmp/out/report.txt"),
            target: wrote.clone(),
            args: Args::default(),
            state: State::Done("done".into()),
        });
        assert!(q.output(91) == Some(wrote), "the queue keeps the name after the job ends");
    }
}
