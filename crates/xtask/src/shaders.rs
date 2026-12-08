use std::path::PathBuf;

const SOURCES: [&str; 3] = ["triangle", "quad", "wui"];

pub fn run(args: &[String]) -> i32 {
    let mut translator: Option<String> = std::env::var("TRANSLATOR").ok();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--translator" => {
                i += 1;
                translator = args.get(i).cloned();
            }
            other => {
                eprintln!("xtask regen-shaders: unknown argument {other}");
                return 2;
            }
        }
        i += 1;
    }
    let Some(translator) = translator.filter(|t| !t.is_empty()) else {
        eprintln!("xtask regen-shaders: set --translator PATH or TRANSLATOR to the WGSL-to-SPIR-V translator");
        return 2;
    };
    let Some(root) = crate::repo_root() else {
        eprintln!("xtask regen-shaders: not inside the repository");
        return 2;
    };
    // A blob is only reproducible if the tool that made it says which version
    // it is: the tree carries no name of its own, the tool introduces itself.
    match std::process::Command::new(&translator).arg("--version").output() {
        Ok(o) => {
            let out = String::from_utf8_lossy(&o.stdout);
            let err = String::from_utf8_lossy(&o.stderr);
            let line = if out.trim().is_empty() { err.trim() } else { out.trim() };
            if line.is_empty() {
                eprintln!("xtask regen-shaders: {translator} did not report a version");
            } else {
                println!("translator: {line}");
            }
        }
        Err(e) => eprintln!("xtask regen-shaders: cannot run {translator} --version: {e}"),
    }
    let shaders = root.join("shaders");
    let out = root.join("src/vk");
    let mut failed = 0;
    for name in SOURCES {
        let src: PathBuf = shaders.join(format!("{name}.wgsl"));
        let dst: PathBuf = out.join(format!("{name}.spv"));
        let status = std::process::Command::new(&translator)
            .arg(&src)
            .arg(&dst)
            .current_dir(&shaders)
            .status();
        match status {
            Ok(s) if s.success() => match std::fs::read(&dst) {
                Ok(bytes) => println!("{name}: {} bytes", bytes.len()),
                Err(e) => {
                    eprintln!("{name}: the translator reported success but {} cannot be read: {e}", dst.display());
                    failed += 1;
                }
            },
            Ok(s) => {
                eprintln!("{name}: the translator exited {s}");
                failed += 1;
            }
            Err(e) => {
                eprintln!("{name}: cannot run {translator}: {e}");
                failed += 1;
            }
        }
    }
    if failed > 0 {
        eprintln!("xtask regen-shaders: {failed} of {} shader(s) did not translate", SOURCES.len());
        return 1;
    }
    0
}
