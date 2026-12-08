























use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};

use crate::Args;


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
    
    Failed(crate::Refusal),
    
    Cancelled,
}

impl State {
    pub fn is_finished(&self) -> bool {
        matches!(self, State::Done(_) | State::Failed(_) | State::Cancelled)
    }

    
    
    pub fn label(&self) -> String {
        match self {
            State::Waiting => "waiting".to_string(),
            State::Running(_) => "working".to_string(),
            State::Done(line) => line.clone(),
            State::Failed(why) => format!("failed: {}", why.text),
            State::Cancelled => "cancelled".to_string(),
        }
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
pub struct Row {
    pub id: u64,
    pub name: String,
    pub state: State,
    pub label: String,
    pub fraction: Option<f32>,
}


#[derive(Clone, Debug, PartialEq)]
pub struct Aggregate {
    pub finished: usize,
    pub total: usize,
    pub failed: usize,
    pub cancelled: usize,
    
    pub fraction: Option<f32>,
}

impl Aggregate {
    
    pub fn label(&self) -> String {
        if self.total == 0 {
            return "no files".to_string();
        }
        format!("{} of {}", self.finished, self.total)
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
    
    
    
    repairs: Mutex<std::collections::HashMap<u64, crate::RepairNote>>,
    
    
    warnings: Mutex<std::collections::HashMap<u64, Vec<crate::formats::warn::Warning>>>,
    
    
    
    reserved: Mutex<std::collections::HashSet<PathBuf>>,
    
    
    
    wake: Mutex<Option<std::sync::Arc<crate::wui::wake::Waker>>>,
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
        
        
        
        
        
        let got = crate::util::Names::process()
            .reserve_among(&want.to_string_lossy(), 10_001)
            .ok()?;
        let cand = PathBuf::from(got);
        self.reserved.lock().unwrap_or_else(|e| e.into_inner()).insert(cand.clone());
        Some(cand)
    }

    
    pub fn rows(&self) -> Vec<Row> {
        let jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        jobs.iter()
            .map(|j| Row {
                id: j.id,
                name: j.name(),
                state: j.state.clone(),
                label: j.state.label(),
                fraction: match &j.state {
                    State::Running(p) => p.fraction(),
                    State::Done(_) => Some(1.0),
                    _ => None,
                },
            })
            .collect()
    }

    pub fn state(&self, id: u64) -> Option<State> {
        let jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        jobs.iter().find(|j| j.id == id).map(|j| j.state.clone())
    }

    
    pub fn warnings(&self, id: u64) -> Vec<crate::formats::warn::Warning> {
        self.warnings.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned().unwrap_or_default()
    }

    
    pub fn repair(&self, id: u64) -> Option<crate::RepairNote> {
        self.repairs.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned()
    }

    pub fn len(&self) -> usize {
        self.jobs.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    
    pub fn aggregate(&self) -> Aggregate {
        let jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        let total = jobs.len();
        let mut finished = 0;
        let mut failed = 0;
        let mut cancelled = 0;
        for j in jobs.iter() {
            match &j.state {
                State::Done(_) => finished += 1,
                State::Failed(_) => {
                    finished += 1;
                    failed += 1;
                }
                State::Cancelled => {
                    finished += 1;
                    cancelled += 1;
                }
                _ => {}
            }
        }
        Aggregate {
            finished,
            total,
            failed,
            cancelled,
            fraction: if total == 0 {
                None
            } else {
                Some(finished as f32 / total as f32)
            },
        }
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
                
                
                crate::util::Names::process().release(&j.target.to_string_lossy());
            }
        }
    }

    
    
    
    
    
    
    pub fn run(self: &Arc<Self>, workers: usize, on_event: impl Fn(Event) + Send + Sync + 'static) {
        self.run_using(workers, crate::convert_detailed, on_event)
    }

    
    
    fn run_using(
        self: &Arc<Self>,
        workers: usize,
        convert: fn(&Args) -> Result<crate::Outcome, crate::Refusal>,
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
                
                
                
                
                
                crate::util::hold_name(&args.target);
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| convert(&args)))
                    .unwrap_or_else(|_| {
                        Err(crate::Refusal::new(
                            crate::RefusalKind::Failed,
                            format!("the converter stopped unexpectedly on {}; nothing was written", args.input),
                        ))
                    });
                crate::util::release_name(&args.target);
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
                if let Ok(w) = woken.wake.lock() {
                    if let Some(w) = w.as_ref() {
                        w.wake();
                    }
                }
            });
        });
        rx
    }

    
    pub fn set_waker(&self, w: std::sync::Arc<crate::wui::wake::Waker>) {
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
    match crate::convert(&args) {
        Ok(line) => State::Done(line),
        Err(why) => State::Failed(crate::Refusal::from(why)),
    }
}

