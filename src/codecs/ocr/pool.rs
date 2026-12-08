













use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;








type Job = *const (dyn Fn(usize) + Sync);




#[derive(Clone, Copy)]
struct SendJob(Job);
unsafe impl Send for SendJob {}

struct State {
    generation: u64,
    job: Option<SendJob>,
    pending: usize,
    shutdown: bool,
    
    panicked: bool,
}

struct Shared {
    st: Mutex<State>,
    start: Condvar,
    done: Condvar,
}

pub struct Pool {
    shared: Arc<Shared>,
    handles: Vec<JoinHandle<()>>,
    n: usize,
    busy: AtomicBool,
}

impl Pool {
    
    pub fn new(n: usize) -> Pool {
        let n = n.max(1);
        let shared = Arc::new(Shared {
            st: Mutex::new(State { generation: 0, job: None, pending: 0, shutdown: false, panicked: false }),
            start: Condvar::new(),
            done: Condvar::new(),
        });
        let mut handles = Vec::new();
        for id in 1..n {
            let sh = Arc::clone(&shared);
            handles.push(std::thread::spawn(move || {
                let mut seen = 0u64;
                loop {
                    let job = {
                        let mut g = sh.st.lock().unwrap();
                        while g.generation == seen && !g.shutdown {
                            g = sh.start.wait(g).unwrap();
                        }
                        if g.shutdown {
                            return;
                        }
                        seen = g.generation;
                        g.job.unwrap().0
                    };
                    
                    
                    let job: &(dyn Fn(usize) + Sync) = unsafe { &*job };
                    
                    
                    let res = catch_unwind(AssertUnwindSafe(|| job(id)));
                    let mut g = sh.st.lock().unwrap();
                    if res.is_err() {
                        g.panicked = true;
                    }
                    g.pending -= 1;
                    if g.pending == 0 {
                        sh.done.notify_one();
                    }
                }
            }));
        }
        Pool { shared, handles, n, busy: AtomicBool::new(false) }
    }

    pub fn threads(&self) -> usize {
        self.n
    }

    
    pub fn run(&self, f: &(dyn Fn(usize) + Sync)) {
        if self.n == 1 {
            f(0);
            return;
        }
        
        
        
        assert!(
            !self.busy.swap(true, Ordering::AcqRel),
            "Pool::run is not reentrant and not safe to call from two threads at once"
        );
        struct Clear<'a>(&'a AtomicBool);
        impl Drop for Clear<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let _clear = Clear(&self.busy);

        
        
        
        
        
        let job: Job = unsafe { std::mem::transmute::<&(dyn Fn(usize) + Sync), Job>(f) };
        {
            let mut g = self.shared.st.lock().unwrap();
            g.job = Some(SendJob(job));
            g.pending = self.n - 1;
            g.panicked = false;
            g.generation += 1;
        }
        self.shared.start.notify_all();
        let mine = catch_unwind(AssertUnwindSafe(|| f(0)));
        let mut g = self.shared.st.lock().unwrap();
        while g.pending > 0 {
            g = self.shared.done.wait(g).unwrap();
        }
        g.job = None;
        let worker_panicked = g.panicked;
        drop(g);
        if let Err(e) = mine {
            std::panic::resume_unwind(e);
        }
        assert!(!worker_panicked, "Pool::run: a worker job panicked");
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.shared.st.lock().unwrap().shutdown = true;
        self.shared.start.notify_all();
        for h in self.handles.drain(..) {
            let _ = h.join();
        }
    }
}

