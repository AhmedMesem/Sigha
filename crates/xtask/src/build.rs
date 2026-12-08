














use std::process::Command;

pub fn run(args: &[String]) -> i32 {
    let mut release = false;
    let mut cpu: Option<String> = None;
    let mut rest: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--release" => release = true,
            "--cpu" => {
                i += 1;
                match args.get(i).map(|s| s.as_str()) {
                    Some("v2") | Some("v3") => cpu = args.get(i).cloned(),
                    Some(other) => {
                        eprintln!("xtask build: --cpu takes v2 or v3, not {other}");
                        return 2;
                    }
                    None => {
                        eprintln!("xtask build: --cpu needs a level: v2 (the default) or v3");
                        return 2;
                    }
                }
            }
            other => rest.push(other.to_string()),
        }
        i += 1;
    }
    let level = cpu.unwrap_or_else(|| "v2".to_string());
    let flag = format!("-C target-cpu=x86-64-{level}");
    println!("xtask build: RUSTFLAGS={flag}");
    if level == "v3" {
        println!("xtask build: v3 needs Haswell or newer - this binary faults on anything older");
    }
    let mut cmd = Command::new("cargo");
    cmd.args(["build", "--offline", "--locked"]);
    if release {
        cmd.arg("--release");
    }
    cmd.args(&rest);
    cmd.env("RUSTFLAGS", &flag);
    match cmd.status() {
        Ok(s) if s.success() => 0,
        Ok(s) => {
            eprintln!("xtask build: cargo build exited {}", s.code().unwrap_or(-1));
            1
        }
        Err(e) => {
            eprintln!("xtask build: could not run cargo: {e}");
            1
        }
    }
}
