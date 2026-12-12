//! Every theorem the crate builds, with the statement the kernel gives it.
//!
//! The claims matrix is a file, and a file written by hand can say a statement
//! the code does not prove: that happened twice on 11 December 2026, once with
//! `a^b` where `a^b` is not a term and once with a monotonicity that is false at
//! base zero. The matrix therefore reads the statement from here and not from
//! its own data, so a cell cannot disagree with the theorem it names.
//!
//! One line per theorem: `name<TAB>statement`. The order is the crate's.

fn main() {
    let mut out = String::new();
    let mut push = |name: &str, prop: &burhan::kernel::Prop| {
        out.push_str(&format!("{name}\t{}\n", burhan::peano::show(prop)));
    };
    for (name, t) in burhan::peano::derived().expect("the peano theorems build") {
        push(name, t.concl());
    }
    for (name, t) in burhan::divmod::derived().expect("the division theorems build") {
        push(name, t.concl());
    }
    for (name, t) in burhan::order::derived().expect("the order theorems build") {
        push(name, t.concl());
    }
    for (name, t) in burhan::zorder::derived().expect("the integer order theorems build") {
        push(name, t.concl());
    }
    print!("{out}");
}
