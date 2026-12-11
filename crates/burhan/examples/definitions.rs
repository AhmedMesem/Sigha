//! Definitions are notation: the kernel checks the expansion.
//! Run: cargo run -p burhan --example definitions
use burhan::defs::Defs;
use burhan::kernel::{refl, succ_congr, succ_add_ax, trans};
use burhan::{peano, Expr, Prop};

fn main() {
    let defs = Defs::parse(
        "\
defs:
double | x | x + x
quad   | x | double(double(x))
",
    )
    .expect("the table parses");

    println!("definitions: {:?}", defs.names());
    println!("double(3 + y) means {}", peano::show_term(&defs.term("double(3 + y)").expect("a term")));
    println!("quad(y) means        {}", peano::show_term(&defs.term("quad(y)").expect("a term")));

    // the statement written with the name, and what it means
    let n = Expr::var("n");
    let sn = Expr::Succ(Box::new(n.clone()));
    let named = Expr::App("double".into(), vec![sn.clone()]);
    let named_rhs = Expr::Succ(Box::new(Expr::Succ(Box::new(Expr::App("double".into(), vec![n.clone()])))));
    println!("stated:  double(S(n)) = S(S(double(n)))");
    println!(
        "means:   {}",
        peano::show(&Prop::Eq(
            defs.expand(&named).expect("unfolds"),
            defs.expand(&named_rhs).expect("unfolds"),
        ))
    );

    // and the kernel proves it
    let step1 = peano::add_succ_at(&sn, &n).expect("add_succ");
    let step2 = succ_congr(&succ_add_ax(&n, &n).expect("succ_add")).expect("succ_congr");
    let proved = trans(&step1, &step2).expect("the middle terms match");
    println!("proved:  {}  under {} hypotheses", peano::show(proved.concl()), proved.hyps().len());

    // a name cannot reach a theorem: the kernel refuses it
    println!("refl(double(S(n))) is refused: {:?}", refl(&named).map(|t| t.concl().clone()));
    println!("trusted rules: {}", peano::TRUSTED.len());
}
