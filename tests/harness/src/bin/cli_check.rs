//! Development harness: `sigha --get`, from the command line to the bytes on disk.
//!
//! Every other network check drives the library. A person drives the binary, and
//! between the two sits `src/cli.rs`: the flags, the append decision, and the write.
//! Nothing was checking that link, which is the one a person actually uses, so this
//! runs the real binary against the same fixture server the other checks drive and
//! compares the bytes of the file it left behind.
//!
//! The cases, and why each one is here:
//!
//!   /plain                      1000 bytes written where there was nothing;
//!   --max-bytes 400             the cap is a refusal and not a cut, so no file is
//!                               written and the sentence names the cap;
//!   --resume-from 400 /range    the rest is appended to a file that already ends at
//!                               byte 400, and the first 400 bytes are still the ones
//!                               that were there;
//!   --resume-from 400 /norange  the server ignores Range, so the answer is the whole
//!                               body from zero and the file is replaced, not extended.
//!                               Same length as the case above and a different file,
//!                               which is why the bytes are compared and not the length;
//!   --resume-from over a file of another length   refused before anything is written;
//!   --out in a folder that does not exist          the failure a person actually hits.
//!
//! Each case prints how many bytes it compared, because a check that prints "ok" over
//! an empty file is the failure this harness exists to catch.
//!
//!   cargo build --bin sigha --bin cli_check && cargo run -p harness --features checks --bin cli_check
//!
//! Exit code is 1 when any check failed, 0 when they all passed.

use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The same port `netsrv` binds, because the URLs below name it.
const PORT: u16 = 8931;

/// The fixture server's body, built the way it builds it: "0123456789" a hundred
/// times. It is written out here rather than fetched through the library, because a
/// check that asks the code under test what the answer should be is not a check.
fn body() -> Vec<u8> {
    let mut out = Vec::with_capacity(1000);
    for _ in 0..100 {
        out.extend_from_slice(b"0123456789");
    }
    out
}

struct Tally {
    pass: usize,
    fail: usize,
}

impl Tally {
    fn new() -> Tally {
        Tally { pass: 0, fail: 0 }
    }

    fn yes(&mut self, name: &str, cond: bool, why: &str) {
        if cond {
            println!("ok   {name}");
            self.pass += 1;
        } else {
            println!("FAIL {name}: {why}");
            self.fail += 1;
        }
    }
}

/// Where the two byte strings first disagree, or the length that differs. A count on
/// its own says nothing about whether the right bytes arrived.
fn first_difference(got: &[u8], want: &[u8]) -> String {
    let shared = got.len().min(want.len());
    for at in 0..shared {
        if got[at] != want[at] {
            return format!("byte {at} is {:#04x} and should be {:#04x}", got[at], want[at]);
        }
    }
    if got.len() == want.len() {
        String::from("no difference, which should not be reachable here")
    } else {
        format!("the first {} bytes agree and the lengths are {} and {}", shared, got.len(), want.len())
    }
}

/// A binary that sits beside this one in the target directory, which is how both are
/// built: `cargo build --bin sigha --bin cli_check` puts them next to each other.
fn sibling(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    let path = exe.parent()?.join(file);
    path.is_file().then_some(path)
}

/// The fixture server, started the way the other checks start it.
fn start_server() -> Option<Child> {
    let server = sibling("netsrv")?;
    let mut child = Command::new(server).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()?;
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        if TcpStream::connect(("127.0.0.1", PORT)).is_ok() {
            return Some(child);
        }
        if let Ok(Some(_)) = child.try_wait() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

/// Run the binary and report whether it said it succeeded, with everything it printed.
/// The two streams are joined because which one carries a refusal is not the point
/// here: that it refused, and what it said, is.
fn run(sigha: &Path, args: &[String]) -> (bool, String) {
    match Command::new(sigha).args(args).output() {
        Ok(out) => {
            let mut said = String::from_utf8_lossy(&out.stdout).into_owned();
            said.push_str(&String::from_utf8_lossy(&out.stderr));
            (out.status.success(), said.trim().to_string())
        }
        Err(e) => (false, format!("the binary could not be started: {e}")),
    }
}

fn main() {
    let sigha = match sibling("sigha") {
        Some(path) => path,
        None => {
            eprintln!("cli_check: sigha is missing beside this binary; build it with `cargo build --bin sigha`");
            std::process::exit(1);
        }
    };
    let mut server = match start_server() {
        Some(child) => child,
        None => {
            eprintln!("cli_check: netsrv is missing beside this binary or did not start; build it with `cargo build -p harness --features checks --bin netsrv`");
            std::process::exit(1);
        }
    };

    let dir = harness::tempdir::unique("sigha-cli-check");
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("cli_check: cannot make {}: {e}", dir.display());
        std::process::exit(1);
    }
    let body = body();
    let at = |path: &str| format!("http://127.0.0.1:{PORT}{path}");
    let file = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let mut t = Tally::new();

    // The plain route: the bytes on disk are the bytes the server sent.
    let a = file("a.bin");
    let (ok, said) = run(&sigha, &[String::from("--get"), at("/plain"), String::from("--out"), a.clone()]);
    t.yes("--get /plain exits 0", ok, &said);
    let got = std::fs::read(&a).unwrap_or_default();
    t.yes(
        &format!("--get /plain writes the body ({} bytes compared)", got.len()),
        got == body,
        &format!("{} bytes on disk, {}", got.len(), first_difference(&got, &body)),
    );

    // The cap. It refuses rather than cutting, and a refusal that wrote a file anyway
    // would be the worst of both.
    let b = file("b.bin");
    let (ok, said) = run(
        &sigha,
        &[String::from("--get"), at("/plain"), String::from("--out"), b.clone(), String::from("--max-bytes"), String::from("400")],
    );
    t.yes("--max-bytes under the resource's length is refused", !ok, "it exited 0");
    t.yes("--max-bytes names the cap it refused at", said.contains("cap"), &said);
    t.yes("--max-bytes left no file behind", !Path::new(&b).exists(), "a file was written anyway");

    // The append. The 400 bytes that were already there have to still be there, which a
    // file full of zeroes would hide, so they are 0xff and nothing else is.
    let c = file("c.bin");
    let _ = std::fs::write(&c, vec![0xffu8; 400]);
    let (ok, said) = run(
        &sigha,
        &[String::from("--get"), at("/range"), String::from("--out"), c.clone(), String::from("--resume-from"), String::from("400")],
    );
    t.yes("--resume-from 400 exits 0", ok, &said);
    let got = std::fs::read(&c).unwrap_or_default();
    let mut want = vec![0xffu8; 400];
    want.extend_from_slice(&body[400..]);
    t.yes(
        &format!("--resume-from 400 appends the rest and keeps what was there ({} bytes compared)", got.len()),
        got == want,
        &format!("{} bytes on disk, {}", got.len(), first_difference(&got, &want)),
    );

    // The server that ignores Range. Same length as the case above, different file.
    let d = file("d.bin");
    let _ = std::fs::write(&d, vec![0xffu8; 400]);
    let (ok, said) = run(
        &sigha,
        &[String::from("--get"), at("/norange"), String::from("--out"), d.clone(), String::from("--resume-from"), String::from("400")],
    );
    t.yes("--resume-from against a server that ignores Range exits 0", ok, &said);
    let got = std::fs::read(&d).unwrap_or_default();
    t.yes(
        &format!("/norange: the file is the whole body written from zero ({} bytes compared)", got.len()),
        got == body,
        &format!("{} bytes on disk, {}", got.len(), first_difference(&got, &body)),
    );

    // A file that does not end where the flag says. Appending there would corrupt it,
    // so this has to be refused before anything is written.
    let e = file("e.bin");
    let _ = std::fs::write(&e, vec![0xffu8; 500]);
    let (ok, said) = run(
        &sigha,
        &[String::from("--get"), at("/range"), String::from("--out"), e.clone(), String::from("--resume-from"), String::from("400")],
    );
    t.yes("--resume-from over a file of another length is refused", !ok, "it exited 0");
    t.yes("and the refusal says why", said.contains("refusing to append"), &said);
    t.yes(
        "and the file it refused to append to is untouched",
        std::fs::read(&e).map(|now| now == vec![0xffu8; 500]).unwrap_or(false),
        "the file changed",
    );

    // The failure a person hits first.
    let f = dir.join("no-such-folder").join("f.bin").to_string_lossy().into_owned();
    let (ok, said) = run(&sigha, &[String::from("--get"), at("/plain"), String::from("--out"), f.clone()]);
    t.yes("--out in a folder that does not exist fails", !ok, "it exited 0");
    t.yes("and it names the path it could not write", said.contains("no-such-folder"), &said);
    t.yes("and it wrote nothing", !Path::new(&f).exists(), "a file appeared");

    let _ = server.kill();
    let _ = server.wait();
    let _ = std::fs::remove_dir_all(&dir);

    println!("\n{} ok, {} failed", t.pass, t.fail);
    std::process::exit(if t.fail == 0 { 0 } else { 1 });
}
