//! Prints the audio rows of the support matrix beside what the route does.
//!
//! A report: it prints every row, counts the ones where the table and the route
//! disagree, and exits zero. There is no frozen list of known disagreements any
//! more - a list of today's answers is a file that says what the code did on the
//! day it was written, and the next disagreement then hides behind it.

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
}
