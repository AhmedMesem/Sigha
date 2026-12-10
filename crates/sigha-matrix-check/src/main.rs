//! Prints the audio rows of the support matrix beside what the route does.
//!
//! `--write-baseline` records today's disagreements into `baseline.txt`, which
//! is what a tree with a known, tracked drift does; a new disagreement is what
//! breaks the build after that.

fn main() {
    let rows = sigha_matrix_check::walk_audio_rows();
    print!("{}", sigha_matrix_check::table(&rows));
    let hard = sigha_matrix_check::disagreements(&rows);
    let soft = sigha_matrix_check::notes(&rows);
    println!(
        "\n{} rows, {} disagree, {} note a decoder tried where the table says none",
        rows.len(),
        hard.len(),
        soft.len()
    );

    if std::env::args().any(|a| a == "--write-baseline") {
        let mut lines: Vec<String> = rows
            .iter()
            .filter(|r| r.hard() || r.soft())
            .map(sigha_matrix_check::Row::key)
            .collect();
        lines.sort();
        let mut text = String::from(
            "# Rows where the matrix and the audio route disagree today.\n\
             # Format: extension declared-state observed-answer\n\
             # Regenerate with: cargo run -p sigha-matrix-check -- --write-baseline\n",
        );
        for line in &lines {
            text.push_str(line);
            text.push('\n');
        }
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("baseline.txt");
        std::fs::write(&path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        println!("wrote {} baseline lines to {}", lines.len(), path.display());
        return;
    }

    let (fresh, gone) = sigha_matrix_check::against_baseline(&rows);
    if !fresh.is_empty() {
        println!("\nnew disagreements, not in the baseline:");
        for key in &fresh {
            println!("  {key}");
        }
    }
    if !gone.is_empty() {
        println!("\nbaseline lines the walk no longer sees (fixed? delete them):");
        for key in &gone {
            println!("  {key}");
        }
    }
    if !fresh.is_empty() || !gone.is_empty() {
        std::process::exit(1);
    }
}
