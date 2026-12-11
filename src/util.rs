pub type Res<T> = Result<T, String>;

pub fn raster_threads() -> usize {
    std::env::var("SIGHA_CPU_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|n| *n >= 1)
        .unwrap_or_else(|| std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1))
}

pub fn ext_of(path: &str) -> String {
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn stem_of(path: &str) -> String {
    std::path::Path::new(path)
        .file_stem()
        .and_then(|e| e.to_str())
        .unwrap_or("out")
        .to_string()
}

pub fn file_name_of(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .and_then(|e| e.to_str())
        .unwrap_or("out")
        .to_string()
}

pub struct Names(());

impl Names {
    pub fn process() -> Names {
        Names(())
    }

    pub fn reserve(&self, want: &str) -> Res<String> {
        free_path_with(want, 1000)
    }

    pub fn reserve_among(&self, want: &str, ceiling: u32) -> Res<String> {
        free_path_with(want, ceiling)
    }

    pub fn resolve(&self, input: &str, target: &str, ext: &str) -> Res<String> {
        resolve_output(input, target, ext)
    }

    pub fn release(&self, name: &str) {
        
        let mut taken = taken_names().lock().unwrap_or_else(|e| e.into_inner());
        let path = std::path::Path::new(name);
        taken.remove(path);
        let origin = claimed_origin().lock().unwrap_or_else(|e| e.into_inner()).remove(path);
        if let Some((want, n)) = origin {
            let mut next = next_candidate().lock().unwrap_or_else(|e| e.into_inner());
            let mark = next.entry(want).or_insert(2);
            *mark = (*mark).min(n);
        }
    }
}

pub fn free_path(want: &str) -> Res<String> {
    free_path_with(want, 1000)
}

fn next_candidate() -> &'static std::sync::Mutex<std::collections::HashMap<String, u32>> {
    static NEXT: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, u32>>> =
        std::sync::OnceLock::new();
    NEXT.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn claimed_origin(
) -> &'static std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, (String, u32)>> {
    static ORIGIN: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, (String, u32)>>,
    > = std::sync::OnceLock::new();
    ORIGIN.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn taken_names() -> &'static std::sync::Mutex<std::collections::HashSet<std::path::PathBuf>> {
    static TAKEN: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<std::path::PathBuf>>> =
        std::sync::OnceLock::new();
    TAKEN.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

std::thread_local! {
    
    static HELD: std::cell::RefCell<Vec<std::path::PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn hold_name(name: &str) {
    HELD.with(|h| h.borrow_mut().push(std::path::PathBuf::from(name)));
}

pub fn release_name(name: &str) {
    HELD.with(|h| {
        let mut v = h.borrow_mut();
        if let Some(i) = v.iter().rposition(|p| p == std::path::Path::new(name)) {
            v.remove(i);
        }
    });
}

fn held_here(p: &std::path::Path) -> bool {
    HELD.with(|h| h.borrow().iter().any(|q| q == p))
}

fn free_path_with(want: &str, ceiling: u32) -> Res<String> {
    let mut taken = taken_names().lock().unwrap_or_else(|e| e.into_inner());
    let p = std::path::Path::new(want);
    if !p.exists() && (!taken.contains(p) || held_here(p)) {
        taken.insert(p.to_path_buf());
        claimed_origin()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(p.to_path_buf(), (want.to_string(), 1));
        next_candidate()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(want.to_string(), 2);
        return Ok(want.to_string());
    }
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("out");
    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
    let parent = p.parent().filter(|d| !d.as_os_str().is_empty());
    
    let start = {
        let next = next_candidate().lock().unwrap_or_else(|e| e.into_inner());
        next.get(want).copied().unwrap_or(2).max(2)
    };
    let scan = |from: u32,
                to: u32,
                taken: &mut std::collections::HashSet<std::path::PathBuf>|
     -> Option<(u32, std::path::PathBuf)> {
        for n in from..to {
            let name = if ext.is_empty() {
                format!("{}-{}", stem, n)
            } else {
                format!("{}-{}.{}", stem, n, ext)
            };
            let cand = match parent {
                Some(d) => d.join(name),
                None => std::path::PathBuf::from(name),
            };
            if !cand.exists() && !taken.contains(&cand) {
                taken.insert(cand.clone());
                return Some((n, cand));
            }
        }
        None
    };
    let found = scan(start, ceiling, &mut taken).or_else(|| {
        if start > 2 {
            scan(2, start, &mut taken)
        } else {
            None
        }
    });
    if let Some((n, cand)) = found {
        claimed_origin()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(cand.clone(), (want.to_string(), n));
        next_candidate()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(want.to_string(), n.saturating_add(1));
        return Ok(cand.to_string_lossy().to_string());
    }
    Err(format!(
        "{}: {} names are already taken beside it, so no free name was found; nothing was written. Move or rename the files, or choose another folder.",
        want, ceiling.saturating_sub(2)
    ))
}

#[cfg(unix)]
fn mode_bits(p: &std::fs::Permissions) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    p.mode() & 0o777
}

#[cfg(not(unix))]
fn mode_bits(_p: &std::fs::Permissions) -> u32 {
    0
}

#[cfg(unix)]
fn marked_read_only(p: &std::fs::Permissions) -> bool {
    mode_bits(p) & 0o200 == 0
}

#[cfg(not(unix))]
fn marked_read_only(p: &std::fs::Permissions) -> bool {
    p.readonly()
}

/// How much of a body a write takes, and whether it stops before the file is
/// given its name.
///
/// The shipped binary always passes `Stop::NONE`: this is the parameter the
/// tests that prove "the whole file or nothing" drive, so that they exercise
/// the write every save goes through instead of a copy of it made for tests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stop {
    /// Write only this many bytes of the body, or all of it.
    pub after: Option<usize>,
    /// Leave the process before the temporary file is given its name.
    pub exit_before_rename: bool,
}

impl Stop {
    /// A write that is not stopped.
    pub const NONE: Stop = Stop { after: None, exit_before_rename: false };

    /// A write that takes `after` bytes of the body and then stops before the
    /// rename, which is the state a save interrupted part way leaves behind.
    pub const fn part_way(after: usize) -> Stop {
        Stop { after: Some(after), exit_before_rename: true }
    }
}

pub fn write_atomic(path: &str, bytes: &[u8]) -> Res<()> {
    write_atomic_with(path, |f| body_of(path, bytes, f, Stop::NONE), Stop::NONE)
}

/// Write a new file at `path`, and never over one that is already there.
///
/// The write is the same as `write_atomic`: a temporary file beside the
/// destination, synced, then landed. The landing is what differs. A rename
/// replaces whatever is at the name, which is right for a save and wrong for
/// an output: two conversions choosing the same name at the same moment, in
/// two processes that cannot see each other's choices, would each land on it,
/// and the second would take the first one's file with nothing reported.
///
/// A hard link fails when something is already at the name, so a name taken in
/// the moment between choosing it and having the bytes ready is not written
/// over: the next free name beside it is taken and the file lands there. If no
/// name is free the write fails and says so; it never falls back to the name it
/// was given.
///
/// The temporary file is made in the destination's own directory, which is what
/// keeps the link inside one filesystem. Moving the temporary file to a shared
/// directory later would make every write fail at the link.
pub fn write_new(path: &str, bytes: &[u8]) -> Res<()> {
    write_new_with(path, |f| body_of(path, bytes, f, Stop::NONE), Stop::NONE)
}

/// The same write as `write_new`, stopped where the caller says.
pub fn write_new_stopped(path: &str, bytes: &[u8], stop: Stop) -> Res<()> {
    write_new_with(path, |f| body_of(path, bytes, f, stop), stop)
}

fn body_of(path: &str, bytes: &[u8], f: &mut std::fs::File, stop: Stop) -> Res<()> {
    use std::io::Write;
    let body = match stop.after {
        Some(k) if k < bytes.len() => &bytes[..k],
        _ => bytes,
    };
    f.write_all(body).map_err(|e| format!("{}: {}", path, e))
}

pub fn write_atomic_with(path: &str, body: impl FnOnce(&mut std::fs::File) -> Res<()>, stop: Stop) -> Res<()> {
    write_landing(path, body, Landing::Replace, &link_files, stop)
}

/// The same write as `write_atomic_with`, landing without replacing anything.
pub fn write_new_with(path: &str, body: impl FnOnce(&mut std::fs::File) -> Res<()>, stop: Stop) -> Res<()> {
    write_landing(path, body, Landing::Fresh, &link_files, stop)
}

/// The same as `write_new_with`, with the landing handed in.
///
/// A filesystem without hard links cannot be had on every machine this is
/// built on, so the decision is a parameter: a test passes a function that
/// refuses the way those filesystems do and runs the path a person with a USB
/// stick takes.
#[cfg(test)]
fn write_new_with_link<F>(path: &str, body: impl FnOnce(&mut std::fs::File) -> Res<()>, link: &F) -> Res<()>
where
    F: for<'a, 'b> Fn(&'a std::path::Path, &'b std::path::Path) -> std::io::Result<()>,
{
    write_landing(path, body, Landing::Fresh, link, Stop::NONE)
}

/// The landing a filesystem with links gets: a hard link from the temporary
/// file to the name, which fails when something is already at the name.
fn link_files(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::hard_link(from, to)
}

#[cfg(test)]
thread_local! {
    /// How many times the weaker landing was taken on this thread. A test can
    /// only assert zero because the tests run on threads of their own.
    static CLAIMS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

enum Claiming {
    /// The name was taken while it was being claimed.
    Taken,
    /// The filesystem refused the claim or the swap.
    Refused(std::io::Error),
}

/// Claim `target` exclusively and put the temporary file's bytes over the claim.
///
/// This is what a filesystem without hard links gets instead of the link. The
/// claim is `create_new`, which is exclusive, so the name is ours before
/// anything is written at it, and the swap is a rename over a file we own,
/// which is not a race. If the swap fails the claim is removed, so a refusal
/// never leaves a file of ours at the name it says nothing was written to.
///
/// The cost on these filesystems, and it is real: a crash between the claim and
/// the swap leaves a zero-length file at the final name. That file is visible,
/// is named, and cannot be mistaken for a finished conversion, which is why it
/// beats writing the bytes straight into the claimed file: a partial file that
/// looks complete is the defect this whole path exists to remove. On a
/// filesystem with links a crash leaves either nothing or the whole file.
fn claim_and_swap(tmp: &std::path::Path, target: &std::path::Path) -> Result<(), Claiming> {
    #[cfg(test)]
    CLAIMS.with(|c| c.set(c.get() + 1));
    match std::fs::OpenOptions::new().write(true).create_new(true).open(target) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(Claiming::Taken),
        Err(e) => return Err(Claiming::Refused(e)),
    }
    if let Err(e) = std::fs::rename(tmp, target) {
        let _ = std::fs::remove_file(target);
        return Err(Claiming::Refused(e));
    }
    Ok(())
}

/// The bookkeeping a landing does once the bytes are at the name.
fn landed(p: &std::path::Path, target: &std::path::Path, path: &str, dir: &std::path::Path) {
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    if target != p {
        // The name was taken between choosing it and having the bytes ready.
        // The report has to say which name was used, or the person is pointed
        // at a file they do not have.
        let asked = p
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string());
        NUMBERED.with(|n| *n.borrow_mut() = Some(asked));
        let used = target.to_string_lossy().into_owned();
        LAST_CLAIM.with(|n| *n.borrow_mut() = Some(used));
    }
}

/// What a write does when something is already at the name it was given.
///
/// This is a separate entry point and not a flag on one writer, because a
/// writer that was not asked to replace should not be able to: with a flag,
/// every existing caller would carry the capability, and one wrong argument
/// would be a file lost with nothing reported.
enum Landing {
    /// A save: the file at the name is the one being replaced, on purpose.
    Replace,
    /// An output: a file at the name is somebody else's, and stays.
    Fresh,
}

/// The permissions a new copy inherits from the file it replaces. A fresh
/// landing replaces nothing, so it inherits nothing and is not refused over a
/// file it is not going to touch.
fn kept_mode_for(
    p: &std::path::Path,
    path: &str,
    landing: &Landing,
) -> Res<Option<std::fs::Permissions>> {
    if matches!(landing, Landing::Fresh) {
        return Ok(None);
    }
    match std::fs::metadata(p) {
        Ok(m) => {
            let mode = m.permissions();
            if marked_read_only(&mode) {
                return Err(format!(
                    "{path}: nothing was written, the file is marked read-only (mode {:03o}), so make it writable or save the edit somewhere else",
                    mode_bits(&mode)
                ));
            }
            Ok(Some(mode))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!(
            "{path}: nothing was written, the file's permissions could not be read, so the new copy could be readable by more people than the old one ({e})"
        )),
    }
}

fn write_landing<F>(
    path: &str,
    body: impl FnOnce(&mut std::fs::File) -> Res<()>,
    landing: Landing,
    link: &F,
    stop: Stop,
) -> Res<()>
where
    F: for<'a, 'b> Fn(&'a std::path::Path, &'b std::path::Path) -> std::io::Result<()>,
{
    let p = std::path::Path::new(path);

    let kept_mode = kept_mode_for(p, path, &landing)?;
    let dir = match p.parent().filter(|d| !d.as_os_str().is_empty()) {
        Some(d) => d.to_path_buf(),
        None => std::path::PathBuf::from("."),
    };
    
    sweep_once(&dir);
    let name = p
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "out".to_string());
    for n in 0..1000u32 {
        let tmp = dir.join(format!(".{}.sigha-tmp-{}-{}", name, std::process::id(), n));
        let mut f = match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{path}: nothing was written, the original is untouched ({e})")),
        };
        if let Err(e) = body(&mut f) {
            drop(f);
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        if let Some(mode) = kept_mode.clone()
            && let Err(e) = std::fs::set_permissions(&tmp, mode) {
                drop(f);
                let _ = std::fs::remove_file(&tmp);
                return Err(format!(
                    "{path}: nothing was written, the original is untouched, because the new copy could not be given the original's permissions ({e})"
                ));
            }
        if let Err(e) = f.sync_all() {
            drop(f);
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("{path}: nothing was written, the original is untouched ({e})"));
        }
        
        drop(f);
        if stop.exit_before_rename {
            std::process::exit(70);
        }
        if matches!(landing, Landing::Replace) {
            return match std::fs::rename(&tmp, p) {
                Ok(()) => {
                    if let Ok(d) = std::fs::File::open(&dir) {
                        let _ = d.sync_all();
                    }
                    Ok(())
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&tmp);
                    Err(format!("{path}: nothing was written, the original is untouched ({e})"))
                }
            };
        }
        let mut target = p.to_path_buf();
        loop {
            match link(&tmp, &target) {
                Ok(()) => {
                    let _ = std::fs::remove_file(&tmp);
                    landed(p, &target, path, &dir);
                    return Ok(());
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let want = target.to_string_lossy().into_owned();
                    match free_path(&want) {
                        Ok(next) => target = std::path::PathBuf::from(next),
                        Err(why) => {
                            let _ = std::fs::remove_file(&tmp);
                            return Err(why);
                        }
                    }
                }
                Err(_) => {
                    // The filesystem will not link: claim the name exclusively
                    // and put the bytes over the claim. This is weaker than a
                    // link by the crash window described on `claim_and_swap`,
                    // and it is confined to the filesystems that cannot link.
                    match claim_and_swap(&tmp, &target) {
                        Ok(()) => {
                            landed(p, &target, path, &dir);
                            return Ok(());
                        }
                        Err(Claiming::Taken) => {
                            let want = target.to_string_lossy().into_owned();
                            match free_path(&want) {
                                Ok(next) => target = std::path::PathBuf::from(next),
                                Err(why) => {
                                    let _ = std::fs::remove_file(&tmp);
                                    return Err(why);
                                }
                            }
                        }
                        Err(Claiming::Refused(e)) => {
                            let _ = std::fs::remove_file(&tmp);
                            return Err(format!(
                                "{path}: nothing was written, the file could not be landed in {} ({e})",
                                dir.display()
                            ));
                        }
                    }
                }
            }
        }
    }
    Err(format!("{path}: nothing was written, the original is untouched, because no temporary file could be made beside it"))
}

thread_local! {
    
    static NUMBERED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

pub fn numbered_fallback() -> Option<String> {
    NUMBERED.with(|n| n.borrow().clone())
}

pub fn clear_numbered_fallback() {
    NUMBERED.with(|n| *n.borrow_mut() = None);
}

thread_local! {
    
    static LAST_CLAIM: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

pub fn hold_last_claim() -> Option<String> {
    let name = LAST_CLAIM.with(|n| n.borrow_mut().take());
    if let Some(ref n) = name {
        hold_name(n);
    }
    name
}

pub fn clear_last_claim() {
    LAST_CLAIM.with(|n| *n.borrow_mut() = None);
}

pub fn resolve_output(input: &str, target: &str, ext: &str) -> Res<String> {
    let p = std::path::Path::new(target);
    let is_dir = p.is_dir() || (!p.exists() && ext_of(target).is_empty());
    let want = if is_dir {
        let name = format!("{}.{}", stem_of(input), ext);
        p.join(name).to_string_lossy().to_string()
    } else {
        target.to_string()
    };
    let got = free_path(&want)?;
    LAST_CLAIM.with(|n| *n.borrow_mut() = Some(got.clone()));
    if got != want {
        let taken = std::path::Path::new(&want)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| want.clone());
        NUMBERED.with(|n| *n.borrow_mut() = Some(taken));
    }
    Ok(got)
}

pub fn human_size(n: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut i = 0;
    sigha_guardmax::note(sigha_guardmax::UTIL_HUMAN_SIZE, v as u64);
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{} {}", n, U[i])
    } else {
        format!("{:.1} {}", v, U[i])
    }
}

pub fn ensure_parent(path: &str) -> Res<()> {
    if let Some(parent) = std::path::Path::new(path).parent()
        && !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create directory {}: {}", parent.display(), e))?;
        }
    Ok(())
}

pub fn which(bin: &str) -> Option<String> {
    which_traced(bin).found
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WhichTrace {
    
    pub found: Option<String>,
    
    pub dirs: Vec<String>,
    
    pub names: Vec<String>,
}

pub fn search_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(d) = exe.parent() {
            dirs.push(d.to_path_buf());
        }
    let path = std::env::var_os("PATH").unwrap_or_default();
    dirs.extend(std::env::split_paths(&path));
    dirs
}

pub fn which_traced(bin: &str) -> WhichTrace {
    let dirs = search_dirs();
    let exts = executable_extensions();
    let exts: Vec<&str> = exts.iter().map(|s| s.as_str()).collect();
    let found = find_in(&dirs, bin, &exts, &|p| p.is_file()).map(|p| p.to_string_lossy().to_string());
    WhichTrace {
        found,
        dirs: dirs.iter().map(|d| d.to_string_lossy().to_string()).collect(),
        names: exts.iter().map(|e| format!("{bin}{e}")).collect(),
    }
}

fn executable_extensions() -> Vec<String> {
    if !cfg!(windows) {
        return vec![String::new()];
    }
    let mut v = vec![String::new()];
    if let Some(pe) = std::env::var_os("PATHEXT") {
        for e in std::env::split_paths(&pe) {
            let e = e.to_string_lossy().to_lowercase();
            if e.starts_with('.') && !v.contains(&e) {
                v.push(e);
            }
        }
    }
    if !v.iter().any(|e| e == ".exe") {
        v.push(".exe".to_string());
    }
    v
}

pub fn find_in(
    dirs: &[std::path::PathBuf],
    bin: &str,
    exts: &[&str],
    exists: &dyn Fn(&std::path::Path) -> bool,
) -> Option<std::path::PathBuf> {
    for dir in dirs {
        if dir.as_os_str().is_empty() {
            continue;
        }
        for ext in exts {
            let p = dir.join(format!("{bin}{ext}"));
            if exists(&p) {
                return Some(p);
            }
        }
    }
    None
}

pub fn asset_dir(rel: &str) -> Option<String> {
    let mut cands: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(d) = exe.parent() {
            cands.push(d.join("assets").join(rel));
            let mut cur = Some(d);
            for _ in 0..5 {
                match cur.and_then(|c| c.parent()) {
                    Some(p) => {
                        cands.push(p.join("assets").join(rel));
                        cur = Some(p);
                    }
                    None => break,
                }
            }
        }
    cands.push(std::path::PathBuf::from("assets").join(rel));
    if let Ok(md) = std::env::var("FILECONV_ASSETS") {
        cands.insert(0, std::path::PathBuf::from(md).join(rel));
    }
    cands
        .into_iter()
        .find(|p| p.is_dir())
        .map(|p| p.to_string_lossy().to_string())
}

pub fn asset(rel: &str) -> Option<String> {
    let exe = std::env::current_exe().ok();
    let env = std::env::var("FILECONV_ASSETS").ok();
    asset_candidates(rel, exe.as_deref(), env.as_deref())
        .into_iter()
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().to_string())
}

/// The places `asset` looks, in the order it looks at them.
///
/// The order is deliberate and should not be rearranged: a portable build (the tar, the
/// AppImage, the Windows exe) carries its own `assets` beside the binary, so the copy next
/// to the executable must win over anything installed on the machine - a portable build
/// shadowed by a system copy would run with fonts its author never chose. A packaged
/// install has no `assets` beside /usr/bin/sigha, which is what the two share directories
/// are for. The working directory comes last so a stray `assets` in whatever directory a
/// user happened to run from cannot shadow either of those.
pub(crate) fn asset_candidates(
    rel: &str,
    exe: Option<&std::path::Path>,
    env: Option<&str>,
) -> Vec<std::path::PathBuf> {
    let mut cands: Vec<std::path::PathBuf> = Vec::new();
    if let Some(md) = env {
        cands.push(std::path::PathBuf::from(md).join(rel));
    }
    if let Some(exe) = exe
        && let Some(d) = exe.parent() {
            cands.push(d.join("assets").join(rel));
            let mut cur = Some(d);
            for _ in 0..5 {
                match cur.and_then(|c| c.parent()) {
                    Some(p) => {
                        cands.push(p.join("assets").join(rel));
                        cur = Some(p);
                    }
                    None => break,
                }
            }
        }
    cands.push(std::path::PathBuf::from("/usr/share/sigha/assets").join(rel));
    cands.push(std::path::PathBuf::from("/usr/local/share/sigha/assets").join(rel));
    cands.push(std::path::PathBuf::from("assets").join(rel));
    cands
}

pub fn temp_dir() -> String {
    let p = std::env::temp_dir().join(format!("fileconv-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&p);
    p.to_string_lossy().to_string()
}

pub use sigha_limits::MAX_PIXELS;

pub fn xml_esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' => o.push(' '),
            
            '\u{FFFE}' | '\u{FFFF}' => {}
            c => o.push(c),
        }
    }
    o
}

/// The same limit and the same sentence, in this crate error type. The words
/// are the base module own, character for character: the adapter changes the
/// type, not the text.
pub fn check_pixels(what: &str, w: u32, h: u32) -> Res<()> {
    // The pixel count comes from the same RGBA arithmetic every decoder uses, so the limit and
    // the allocation it guards cannot drift apart.
    let n = sigha_limits::rgba_bytes(w, h).map_or(u64::MAX, |bytes| bytes / 4);
    if n > MAX_PIXELS {
        return Err(format!(
            "{what}: the picture claims {w} x {h} pixels ({} megapixels), which is too large to open safely; the limit is {} megapixels",
            n / 1_000_000,
            MAX_PIXELS / 1_000_000
        ));
    }
    Ok(())
}

pub fn output_within(
    cmd: &mut std::process::Command,
    limit: std::time::Duration,
) -> std::io::Result<std::process::Output> {
    use std::io::Read;
    use std::process::Stdio;
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let mut so = child.stdout.take();
    let mut se = child.stderr.take();
    let t_out = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(s) = so.as_mut() {
            let _ = s.read_to_end(&mut b);
        }
        b
    });
    let t_err = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(s) = se.as_mut() {
            let _ = s.read_to_end(&mut b);
        }
        b
    });
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait()? {
            break Some(st);
        }
        if start.elapsed() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    match status {
        Some(status) => {
            let stdout = t_out.join().unwrap_or_default();
            let stderr = t_err.join().unwrap_or_default();
            Ok(std::process::Output { status, stdout, stderr })
        }
        None => {
            
            Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("did not finish within {} seconds and was stopped", limit.as_secs()),
            ))
        }
    }
}

pub struct Scratch(std::path::PathBuf);

// The number in a scratch folder's name is this process's own count, and it is
// never reset: not per folder, not per call. A number counted from zero for each
// base hands the same name out again as soon as the call that held it is dropped,
// and on Windows a name whose previous holder is still being removed answers
// ERROR_ACCESS_DENIED to the next create instead of "already exists", so the
// retry below never sees it as a collision and the run stops. That is how
// `tests/repair.rs` failed on the Windows job (`...\.sigha-scratch-8576-0:
// Access is denied. (os error 5)`), and
// `a_scratch_name_is_never_handed_out_twice` is the part of it that does not need
// Windows.
static SCRATCH_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl Scratch {
    pub fn beside(dir: &str) -> Res<Scratch> {
        let base = if dir.is_empty() { std::path::PathBuf::from(".") } else { std::path::PathBuf::from(dir) };
        std::fs::create_dir_all(&base).map_err(|e| format!("{}: {}", dir, e))?;
        sweep_once(&base);
        // The cap is only a way out: each attempt takes a number this process has
        // not used, so a collision here means a folder left by a dead process
        // whose pid came back.
        for _ in 0..1000u32 {
            let n = SCRATCH_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let p = base.join(format!(".sigha-scratch-{}-{}", std::process::id(), n));
            match std::fs::create_dir(&p) {
                Ok(()) => return Ok(Scratch(p)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("{}: {}", p.display(), e)),
            }
        }
        Err(format!("{}: could not make a scratch folder", dir))
    }
    pub fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn sweep_stale(dir: &std::path::Path) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        
        Err(_) => return,
    };
    let mut files = 0usize;
    let mut folders = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some((pid, is_scratch)) = debris_owner(name) else { continue };
        if pid_alive(pid) {
            continue;
        }
        
        let md = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let gone = if is_scratch {
            md.is_dir() && std::fs::remove_dir_all(entry.path()).is_ok()
        } else {
            md.is_file() && std::fs::remove_file(entry.path()).is_ok()
        };
        if gone {
            if is_scratch {
                folders += 1;
            } else {
                files += 1;
            }
        }
    }
    let total = files + folders;
    if total == 0 {
        return;
    }
    
    eprintln!(
        "{}: removed {total} left behind by a run that was interrupted (temporary files sigha made there, not your files)",
        dir.display()
    );
    crate::trace::log(
        "util",
        &format!("swept {total} leftover(s) in {} ({files} file(s), {folders} folder(s))", dir.display()),
    );
}

static SWEPT: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn sweep_once(dir: &std::path::Path) {
    let key = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    {
        
        let mut seen = SWEPT.lock().unwrap_or_else(|e| e.into_inner());
        if seen.iter().any(|p| p == &key) {
            return;
        }
        seen.push(key);
    }
    sweep_stale(dir);
}

fn debris_owner(name: &str) -> Option<(u32, bool)> {
    if let Some(rest) = name.strip_prefix(".sigha-scratch-") {
        return pid_and_n(rest).map(|pid| (pid, true));
    }
    
    let (head, rest) = name.rsplit_once(".sigha-tmp-")?;
    if !head.starts_with('.') {
        return None;
    }
    pid_and_n(rest).map(|pid| (pid, false))
}

fn pid_and_n(rest: &str) -> Option<u32> {
    let (pid, n) = rest.split_once('-')?;
    let decimal = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !decimal(pid) || !decimal(n) {
        return None;
    }
    let pid: u32 = pid.parse().ok()?;
    if n.parse::<u32>().is_err() {
        return None;
    }
    if pid == 0 {
        return None;
    }
    Some(pid)
}

#[cfg(unix)]
fn pid_alive(pid: u32) -> bool {
    
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    sigha_guardmax::note(sigha_guardmax::UTIL_PID, u64::from(pid));
    if pid > i32::MAX as u32 {
        
        return false;
    }
    
    if unsafe { kill(pid as i32, 0) } == 0 {
        return true;
    }
    
    std::io::Error::last_os_error().raw_os_error() == Some(1)
}

#[cfg(windows)]
fn pid_alive(pid: u32) -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
        fn GetExitCodeProcess(handle: *mut std::ffi::c_void, code: *mut u32) -> i32;
        fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    const ERROR_ACCESS_DENIED: i32 = 5;
    
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            
            return std::io::Error::last_os_error().raw_os_error() == Some(ERROR_ACCESS_DENIED);
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut code);
        CloseHandle(handle);
        ok != 0 && code == STILL_ACTIVE
    }
}

#[cfg(not(any(unix, windows)))]
fn pid_alive(_pid: u32) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sigha-util-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    // A scratch name has to be one nothing else in this process has used. The
    // name is `<pid>-<n>` with `n` counted from zero for each base folder, so a
    // name is handed out again as soon as the call that held it is dropped - and
    // on Windows a name whose previous holder is still being removed answers
    // ERROR_ACCESS_DENIED to the next create, not "already exists". The loop in
    // `beside` retries only on "already exists", so that window is a failure, and
    // CI has taken it: `tests/repair.rs` panicked with
    // `...\.sigha-scratch-8576-0: Access is denied. (os error 5)` on the Windows
    // job. This test is the part of that which does not need Windows: the name
    // must not come back at all.
    #[test]
    fn a_scratch_name_is_never_handed_out_twice() {
        let dir = scratch("names");
        let base = dir.to_str().unwrap().to_string();
        let mut seen: Vec<std::path::PathBuf> = Vec::new();
        for _ in 0..8 {
            let s = Scratch::beside(&base).expect("a scratch folder");
            seen.push(s.path().to_path_buf());
            drop(s);
        }
        let mut unique = seen.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(
            unique.len(),
            seen.len(),
            "a scratch name came back after it was dropped: {seen:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_marked_read_only_is_refused_and_comes_back_unchanged() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("readonly");
        let file = dir.join("notes.txt");
        std::fs::write(&file, b"first").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).unwrap();
        let err = write_atomic(file.to_str().unwrap(), b"second")
            .expect_err("a file marked read-only must be refused, not replaced");
        assert!(err.contains("read-only"), "the refusal must say why: {err}");
        assert_eq!(
            std::fs::read(&file).unwrap(),
            b"first",
            "the file must come back byte for byte, with nothing written over it"
        );
        let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The reservation that keeps two conversions apart is one process's own set
    // of names: another process has an empty set of its own and cannot see this
    // one's. So two conversions into one folder both pick the same free name,
    // the name is chosen when the work starts, and the file lands later. The
    // landing replaces whatever is at the destination, so the conversion that
    // lands second deletes the first one's finished file and says nothing: the
    // survivor looks correct and nobody is told a file went missing.
    //
    // The child process below is a real second process doing what a conversion
    // does, pick a name and then land a file, so the two claims really are two
    // processes' claims rather than one process pretending. The order is fixed
    // rather than raced, because a race that sometimes passes is not a witness.
    #[test]
    fn a_file_another_conversion_landed_under_our_name_is_not_lost() {
        let dir = scratch("race");
        let out = dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let out_s = out.to_str().unwrap().to_string();

        // this conversion picks its name first, and nothing is at it yet
        let ours = Names::process()
            .resolve("page.png", &out_s, "pdf")
            .expect("a free name in an empty folder");

        // a second process picks a name from its own empty set and lands its file
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "util::tests::a_second_process_lands_a_file_where_it_is_told",
                "--nocapture",
            ])
            .env("SIGHA_NAMES_RACE_DIR", &out_s)
            .output()
            .expect("the test binary runs as a second process");
        assert!(
            child.status.success(),
            "the second process must land its file: {}",
            String::from_utf8_lossy(&child.stderr)
        );
        let theirs = String::from_utf8_lossy(
            &std::fs::read(&ours).expect("the second process landed a file under the name it picked"),
        )
        .into_owned();
        assert_eq!(
            theirs, "the other conversion's finished file",
            "the second process must have taken the same name, which is the defect"
        );

        // our conversion lands now, at the name it picked before theirs existed
        let landed = write_new(&ours, b"this conversion's file");

        assert_eq!(
            String::from_utf8_lossy(&std::fs::read(&ours).unwrap_or_default()).into_owned(),
            theirs,
            "a file another conversion landed under this name must still be there: the landing replaced a finished file instead of taking another name or failing"
        );
        if landed.is_ok() {
            let mut found = false;
            for e in std::fs::read_dir(&out).unwrap() {
                if std::fs::read(e.unwrap().path()).unwrap_or_default()
                    == b"this conversion's file"
                {
                    found = true;
                }
            }
            assert!(
                found,
                "a write that says it landed must leave its bytes somewhere in the folder"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The second process for the test above: it picks a free name in the folder
    // it is given and lands a file there, the way a conversion does. Run by
    // cargo like any other test, it does nothing unless it was told where.
    #[test]
    fn a_second_process_lands_a_file_where_it_is_told() {
        let Ok(dir) = std::env::var("SIGHA_NAMES_RACE_DIR") else {
            return;
        };
        let name = Names::process()
            .resolve("page.png", &dir, "pdf")
            .expect("a free name in an empty folder");
        write_new(&name, b"the other conversion's finished file").expect("the child lands its file");
    }

    #[cfg(unix)]
    #[test]
    fn a_save_keeps_the_mode_the_file_had() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("mode");
        let file = dir.join("notes.txt");
        std::fs::write(&file, b"first").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
        write_atomic(file.to_str().unwrap(), b"second").expect("a writable file must be replaced");
        assert_eq!(std::fs::read(&file).unwrap(), b"second");
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640, "the new copy must keep the mode the old one had");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_resolutions_of_one_name_are_two_names() {
        let dir = scratch("two-names");
        let input = dir.join("report.txt");
        std::fs::write(&input, b"x").unwrap();
        let out = dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let input = input.to_string_lossy().into_owned();
        let out = out.to_string_lossy().into_owned();
        let first = resolve_output(&input, &out, "pdf").expect("the first name is free");
        let second =
            resolve_output(&input, &out, "pdf").expect("a second name has to be found beside it");
        assert_ne!(
            first, second,
            "two conversions into one folder were handed one name, so the second lands on the first"
        );
        assert_eq!(file_name_of(&first), "report.pdf");
        assert_eq!(file_name_of(&second), "report-2.pdf");
        let third = resolve_output(&input, &out, "pdf").expect("a third name");
        assert_ne!(third, first, "a claimed name is not handed out again");
        assert_ne!(third, second, "a claimed name is not handed out again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_released_name_is_handed_out_again() {
        let dir = scratch("release-name");
        let want = dir.join("out.png").to_string_lossy().into_owned();
        let names = Names::process();
        let first = names.reserve(&want).expect("a free name");
        assert_eq!(first, want, "a free name comes back as asked");
        let second = names.reserve(&want).expect("a name beside it");
        assert_ne!(second, want, "a name that is claimed is not handed out twice");
        names.release(&first);
        let again = names.reserve(&want).expect("the released name is free again");
        assert_eq!(again, want, "a released name comes back, or a folder fills up over one run");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_file_lands_beside_a_name_that_is_taken() {
        let dir = scratch("fresh-landing");
        let path = dir.join("report.pdf");
        let p = path.to_string_lossy().into_owned();
        clear_numbered_fallback();
        write_new(&p, b"first").expect("the name is free");
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        write_new(&p, b"second").expect("a taken name is another name, not an error");
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"first",
            "a new file must never be written over one that is already there"
        );
        let beside = dir.join("report-2.pdf");
        assert_eq!(
            std::fs::read(&beside).unwrap(),
            b"second",
            "the second write lands beside the first"
        );
        assert_eq!(
            numbered_fallback().as_deref(),
            Some("report.pdf"),
            "the report has to say which name was taken, or the person is pointed at a file they did not get"
        );
        clear_numbered_fallback();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_file_leaves_no_temporary_behind() {
        let dir = scratch("fresh-temp");
        let path = dir.join("out.png").to_string_lossy().into_owned();
        write_new(&path, b"bytes").expect("the name is free");
        assert_eq!(std::fs::read(&path).unwrap(), b"bytes");
        let left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("sigha-tmp"))
            .collect();
        assert!(left.is_empty(), "a landed file leaves no temporary beside it: {left:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_save_still_replaces_the_file_it_was_given() {
        let dir = scratch("save-replaces");
        let path = dir.join("notes.txt").to_string_lossy().into_owned();
        std::fs::write(&path, b"first").unwrap();
        write_atomic(&path, b"second").expect("a save replaces the file it names");
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        assert!(
            !dir.join("notes-2.txt").exists(),
            "a save must not leave the old file behind under a second name"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn names_in(dir: &std::path::Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    /// The way a filesystem with no hard links refuses one.
    fn no_links(_from: &std::path::Path, _to: &std::path::Path) -> std::io::Result<()> {
        Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
    }

    #[test]
    fn a_filesystem_without_links_lands_the_file_anyway() {
        let dir = scratch("no-links");
        let path = dir.join("out.pdf").to_string_lossy().into_owned();
        clear_numbered_fallback();
        write_new_with_link(
            &path,
            |f| {
                use std::io::Write;
                f.write_all(b"bytes").map_err(|e| e.to_string())
            },
            &no_links,
        )
        .expect("a filesystem that cannot link still has to take the file");
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"bytes",
            "the whole file has to be there, not a claim left behind"
        );
        assert_eq!(
            names_in(&dir),
            vec!["out.pdf".to_string()],
            "one file, whole, and no temporary or placeholder left beside it"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_filesystem_without_links_still_keeps_the_name_exclusive() {
        let dir = scratch("no-links-taken");
        let path = dir.join("out.pdf").to_string_lossy().into_owned();
        std::fs::write(&path, b"first").unwrap();
        clear_numbered_fallback();
        write_new_with_link(
            &path,
            |f| {
                use std::io::Write;
                f.write_all(b"second").map_err(|e| e.to_string())
            },
            &no_links,
        )
        .expect("a taken name is another name, not an error");
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"first",
            "the claim must fail on the file that is there, not write over it"
        );
        assert_eq!(
            std::fs::read(dir.join("out-2.pdf")).unwrap(),
            b"second",
            "the second write lands beside the first"
        );
        assert_eq!(
            names_in(&dir),
            vec!["out-2.pdf".to_string(), "out.pdf".to_string()],
            "two files and nothing else: no placeholder and no temporary left behind"
        );
        clear_numbered_fallback();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_filesystem_that_links_never_reaches_the_weaker_landing() {
        let dir = scratch("links-only");
        let path = dir.join("out.pdf").to_string_lossy().into_owned();
        write_new(&path, b"bytes").expect("the link lands it");
        assert_eq!(std::fs::read(&path).unwrap(), b"bytes");
        assert_eq!(
            CLAIMS.with(|c| c.get()),
            0,
            "a filesystem that links must never take the claim and swap path, which is the weaker guarantee"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_landing_the_filesystem_refuses_says_so_and_names_the_folder() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("landing-refused");
        let path = dir.join("out.pdf").to_string_lossy().into_owned();
        let folder = dir.clone();
        // The temporary file is made in the folder and the landing comes after
        // it, so making the folder read-only in between produces the refusal a
        // filesystem that can neither link nor claim gives, on this machine.
        let err = write_new_with(&path, |f| {
            use std::io::Write;
            f.write_all(b"bytes").map_err(|e| e.to_string())?;
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555))
                .map_err(|e| e.to_string())
        }, Stop::NONE)
        .expect_err("a landing the filesystem refuses must not report success");
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755));
        assert!(err.contains("nothing was written"), "{err}");
        assert!(
            err.contains(dir.to_string_lossy().as_ref()),
            "the message has to name the folder the file could not be landed in: {err}"
        );
        assert!(
            !std::path::Path::new(&path).exists(),
            "a refused landing leaves nothing at the name"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod asset_order_tests {
    use super::*;

    #[test]
    fn the_candidate_order_keeps_a_portable_build_ahead_of_an_installed_one() {
        let c = asset_candidates(
            "fonts/NotoNaskhArabic-Regular.ttf",
            Some(std::path::Path::new("/opt/sigha/bin/sigha")),
            Some("/custom"),
        );
        // This test is about the order the candidates come in, not about the separator
        // between them: the candidates are built by joining parts, so on Windows a single
        // path can legitimately carry both kinds of separator and no expected string
        // written by hand survives that. Both sides are normalised to '/' and the
        // assertions are made on the normalised forms, so a change of order still fails
        // and a change of separator does not.
        let norm = |p: &str| p.replace('\\', "/");
        let s: Vec<String> = c.iter().map(|p| norm(&p.to_string_lossy())).collect();
        let want = |parts: &[&str]| -> String {
            norm(&parts.iter().fold(std::path::PathBuf::new(), |p, part| p.join(part)).to_string_lossy())
        };
        assert_eq!(s[0], want(&["/custom", "fonts", "NotoNaskhArabic-Regular.ttf"]), "the environment override comes first");
        assert_eq!(
            s[1],
            want(&["/opt/sigha/bin", "assets", "fonts", "NotoNaskhArabic-Regular.ttf"]),
            "the copy beside the binary comes second"
        );
        let share = s
            .iter()
            .position(|p| *p == want(&["/usr/share/sigha", "assets", "fonts", "NotoNaskhArabic-Regular.ttf"]))
            .expect("the installed share directory must be searched");
        assert!(
            s.contains(&want(&["/usr/local/share/sigha", "assets", "fonts", "NotoNaskhArabic-Regular.ttf"])),
            "a local install must be searched: {s:?}"
        );
        let cwd = s
            .iter()
            .position(|p| *p == want(&["assets", "fonts", "NotoNaskhArabic-Regular.ttf"]))
            .expect("the working directory is still searched, last");
        assert!(share < cwd, "the share directory is looked in before the working directory: {s:?}");
        assert_eq!(
            s.last().unwrap(),
            &want(&["assets", "fonts", "NotoNaskhArabic-Regular.ttf"]),
            "the working directory is last"
        );
    }
}
