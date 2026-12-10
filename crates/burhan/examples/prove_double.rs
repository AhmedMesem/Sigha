use burhan::machine::*;
fn main() {
    let k: u128 = (1u128 << 63) - 1;
    let (pre, proofs, expr) = prove_double_plus_one(k).unwrap();
    println!("function: {expr:?}\nprecondition: {pre:?}");
    for t in &proofs { println!("proved: {:?}  under {:?}", t.concl(), t.hyps()); }
    let c = certify_no_overflow(&expr, &pre, &proofs).unwrap();
    println!("certified: {} arithmetic nodes cannot leave u64 when x <= {k}", c.nodes_checked);
    println!("bound + 1 refused: {:?}", prove_double_plus_one(k + 1).err());
}
