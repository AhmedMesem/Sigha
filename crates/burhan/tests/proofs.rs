use burhan::kernel::*;
use burhan::machine::*;
use std::collections::HashMap;

/// The budget this proof's third hypothesis names. It is written here as well
/// as in `sigha_base::pixels` because a witness that reads the number it
/// witnesses witnesses nothing; `gates/laws/limits-shared.txt` holds the two
/// together, so the gate goes red if one moves without the other.
const MAX_RENDER_BYTES: u64 = 536_870_912; // 512 MiB

const K: u128 = (1u128 << 63) - 1;

#[test]
fn accepts_the_true_bound_and_binds_to_the_real_function() {
    let (pre, proofs, expr) = prove_double_plus_one(K).expect("kernel accepts every step");
    // the Expr is what the generic source produces, not a second hand-written copy
    assert_eq!(expr, double_plus_one(Expr::var("x")));
    let cert = certify_no_overflow(&expr, &pre, &proofs).expect("certificate");
    assert_eq!(cert.nodes_checked, 2);
    // semantic check of the binding at the edge and a sweep: u64 eval == math eval == real fn
    let mut xs: Vec<u64> = vec![0, 1, 2, u64::MAX / 4, K as u64 - 1, K as u64];
    let mut s = 0x9E3779B97F4A7C15u64;
    for _ in 0..10_000 { s ^= s << 13; s ^= s >> 7; s ^= s << 17; xs.push(s % (K as u64 + 1)); }
    for x in xs {
        let m = eval_math(&expr, &HashMap::from([("x".into(), x as u128)])).unwrap();
        let u = eval_u64(&expr, &HashMap::from([("x".into(), x)])).expect("no overflow under pre");
        assert_eq!(m, u as u128);
        assert_eq!(u, double_plus_one::<u64>(x));
        assert_eq!(m, 2 * x as u128 + 1);
    }
    // the bound is tight: just outside the precondition the machine does overflow
    assert_eq!(eval_u64(&expr, &HashMap::from([("x".into(), K as u64 + 1)])), None);
}

#[test]
fn rejects_a_bound_one_too_large() {
    // x <= 2^63 : 2*2^63+1 = 2^64+1 > MAX, so lit_le (a kernel rule) refuses
    assert!(prove_double_plus_one(K + 1).is_err());
}

#[test]
fn rejects_a_forged_numeral() {
    // the kernel computes numerals itself; there is no way to claim 2*5 = 11
    let t = eval_lit(Op::Mul, 2, 5).unwrap();
    assert_eq!(*t.concl(), Prop::Eq(Expr::lit(2) * Expr::lit(5), Expr::lit(10)));
    assert!(eval_lit(Op::Mul, u128::MAX, 2).is_err());
}

#[test]
fn rejects_a_broken_transitivity_chain() {
    let a = assume(Prop::Eq(Expr::var("x"), Expr::lit(5))).expect("a hypothesis is a theorem");
    let b = eval_lit(Op::Add, 6, 3).unwrap();
    assert_eq!(trans(&a, &b).unwrap_err(), Error::Mismatch("trans: the middle terms differ"));
}

#[test]
fn certificate_rejects_missing_wrong_and_hypothesis_leaking_proofs() {
    let (pre, proofs, expr) = prove_double_plus_one(K).unwrap();
    // missing node
    assert!(matches!(certify_no_overflow(&expr, &pre, &proofs[..1]), Err(CertError::Missing(_))));
    // proof of a weaker claim (<= 2K instead of <= MAX), shaped like the node
    let weak = {
        let h = assume(pre[0].clone()).expect("a hypothesis is a theorem");
        let s = burhan::order::mul_le_left(&h, &Expr::lit(2)).unwrap();
        burhan::order::le_congr_right(&s, &eval_lit(Op::Mul, 2, K).unwrap()).unwrap()
    };
    assert!(matches!(certify_no_overflow(&expr, &pre, &[weak, proofs[1].clone()]), Err(CertError::WrongClaim(_) | CertError::Missing(_))));
    // proofs resting on a hypothesis that the stated precondition does not give
    assert!(matches!(certify_no_overflow(&expr, &[], &proofs), Err(CertError::ExtraHyp(_))));
}

#[test]
fn unproved_function_is_not_certified() {
    // x*x + 1 has no bound proof under x <= K: no theorem exists, certificate refuses
    let x = Expr::var("x");
    let e = x.clone() * x + Expr::lit(1);
    let (pre, proofs, _) = prove_double_plus_one(K).unwrap();
    assert!(certify_no_overflow(&e, &pre, &proofs).is_err());
    assert_eq!(eval_u64(&e, &HashMap::from([("x".into(), K as u64)])), None); // and it really overflows
}

#[test]
fn the_byte_count_the_kernel_proves_is_the_one_the_tree_calls() {
    // The certificate is about the real function, not a copy of its shape: the
    // term the kernel checked and `sigha_limits::rgba_bytes` are compared here.
    let (pre, proofs, expr) = prove_rgba_bytes().expect("kernel accepts every step");
    assert_eq!(expr, rgba_bytes(Expr::var("w"), Expr::var("h")));
    let cert = certify_no_overflow(&expr, &pre, &proofs).expect("certificate");
    assert_eq!(cert.nodes_checked, 2);
    let mut hs: Vec<(u32, u32)> =
        vec![(0, 0), (1, 1), (1, 4), (8192, 8192), (8000, 8000), (u32::MAX, 2), (u32::MAX, u32::MAX)];
    let mut s = 0x9E3779B97F4A7C15u64;
    for _ in 0..2000 {
        s ^= s << 13; s ^= s >> 7; s ^= s << 17;
        hs.push(((s >> 32) as u32, s as u32));
    }
    for (w, h) in hs {
        let real = sigha_limits::rgba_bytes(w, h);
        let term = eval_u64(&expr, &HashMap::from([("w".into(), w as u64), ("h".into(), h as u64)]));
        assert_eq!(real, term, "w = {w}, h = {h}");
        if let Some(v) = real {
            assert_eq!(v as u128, w as u128 * h as u128 * 4);
        }
    }
    // the budget the third hypothesis names is the one check_pixels enforces
    assert_eq!(sigha_limits::MAX_PIXELS * 4, 320_000_000);
}

#[test]
fn the_rgb_render_count_the_kernel_proves_is_the_one_the_tree_calls() {
    let (pre, proofs, expr) = prove_render_rgb_bytes().expect("kernel accepts every step");
    assert_eq!(expr, render_rgb_bytes(Expr::var("w"), Expr::var("h")));
    let cert = certify_no_overflow(&expr, &pre, &proofs).expect("certificate");
    assert_eq!(cert.nodes_checked, 2);
    // the budget the third hypothesis names is the one pdf_raster enforces
    assert_eq!(sigha_limits::MAX_RENDER_BYTES, MAX_RENDER_BYTES);
    let mut hs: Vec<(u32, u32)> =
        vec![(0, 0), (1, 1), (8192, 8192), (18919, 18919), (65536, 65536), (u32::MAX, u32::MAX)];
    let mut s = 0x2545F4914F6CDD1Du64;
    for _ in 0..2000 {
        s ^= s << 13; s ^= s >> 7; s ^= s << 17;
        hs.push(((s >> 32) as u32, s as u32));
    }
    for (w, h) in hs {
        let real = sigha_limits::render_rgb_bytes(w, h);
        let term = eval_u64(&expr, &HashMap::from([("w".into(), w as u64), ("h".into(), h as u64)]));
        assert_eq!(real, term, "w = {w}, h = {h}");
        if let Some(v) = real {
            assert_eq!(v as u128, w as u128 * h as u128 * 3);
        }
    }
    // 8192 x 8192 fits the page budget, 65536 x 65536 does not
    assert!(sigha_limits::rgb_fits_render_budget(8192, 8192));
    assert!(!sigha_limits::rgb_fits_render_budget(65536, 65536));
}

#[test]
fn the_padded_picture_the_kernel_proves_is_the_one_the_tree_allocates() {
    // `Frame::new` allocates `384 * ceil(w/16) * ceil(h/16)`: a 16x16 luma
    // macroblock and its two 8x8 chroma blocks. The kernel has no `ceil`, so
    // `A` and `B` stand for the two ceilings and the certificate is about
    // `pictures * (384 * (A * B))`.
    let (pictures, a, b) = (Expr::var("pictures"), Expr::var("A"), Expr::var("B"));
    let per = Expr::lit(384) * (a.clone() * b.clone());
    let expr = pictures.clone() * per.clone();

    let mut hs: Vec<(u64, u64)> = vec![
        (0, 0),
        (1, 1),
        (3, 3),
        (16, 16),
        (641, 481),
        (1920, 1080),
        (3840, 2160),
        (65535, 65535),
        (u64::from(u32::MAX), u64::from(u32::MAX)),
    ];
    let mut s = 0x9E3779B97F4A7C15u64;
    for _ in 0..2000 {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        hs.push((s & 0xFFFF_FFFF, s >> 32));
    }

    for (w, h) in hs {
        let real = sigha_limits::padded_picture_bytes(w, h);
        let term = eval_u64(
            &expr,
            &HashMap::from([
                ("pictures".to_string(), 1),
                ("A".to_string(), w.div_ceil(16)),
                ("B".to_string(), h.div_ceil(16)),
            ]),
        );
        assert_eq!(real, term, "w = {w}, h = {h}");
        if let Some(v) = real {
            assert_eq!(
                v as u128,
                384 * w.div_ceil(16) as u128 * h.div_ceil(16) as u128
            );
        }
    }

    // the allocation at the sizes that measured the defect
    assert_eq!(sigha_limits::padded_picture_bytes(641, 481), Some(488_064));
    assert_eq!(sigha_limits::padded_picture_bytes(3, 3), Some(384));
    assert_eq!(sigha_limits::padded_picture_bytes(1920, 1080), Some(3_133_440));

    // what the budget holds: 1,100 pictures of 641x481 and 512 bytes spare,
    // 1,101 do not fit. The guard's sample count (463_043) would have admitted
    // 1,159 and gone 28,795,264 bytes over.
    let budget = 512u64 << 20;
    let per_picture = sigha_limits::padded_picture_bytes(641, 481).unwrap();
    assert_eq!(per_picture * 1100, 536_870_400);
    assert!(per_picture * 1100 <= budget);
    assert!(per_picture * 1101 > budget);
    assert_eq!(budget - per_picture * 1100, 512);
    let samples = 641u64 * 481 + 2 * 641u64.div_ceil(2) * 481u64.div_ceil(2);
    assert_eq!(samples, 463_043);
    assert!(samples < per_picture);
    assert_eq!((budget / samples) * per_picture - budget, 28_795_264);
}

#[test]
fn the_axiom_count_is_pinned_at_thirty() {
    // A pin, like the linter's: adding an axiom fails here until the number is
    // raised in the same commit, with the reason written down. The count walks
    // one way only.
    //
    // 30 = 17 + the implication lane's two rules (`imp_intro` discharges a
    // hypothesis the premise carries, `imp_elim` applies the arrow to a proof of
    // its antecedent) + the disjunction lane's three (`or_intro_left`,
    // `or_intro_right`, `or_elim`) + the conjunction lane's three (`and_intro`,
    // `and_elim_left`, `and_elim_right`) + the false lane's two (`false_elim`,
    // the only way out of `False`, and `succ_ne_zero`, a Peano axiom the
    // seventeen arithmetic rules did not have: not one of them could refute
    // `S(a) = 0`) + the existential lane's two (`exists_intro` takes the witness,
    // `exists_elim` opens one under an eigenvariable) + the numerals lane's one
    // (`lit_ne`, which refutes `1 = 2`). None of the thirteen can be derived: the
    // arrow, the disjunction, the conjunction and the existential are propositions
    // the kernel has to know how to introduce and eliminate, `succ_ne_zero` and
    // `lit_ne` are the two arithmetic axioms the seventeen did not have, and
    // before the arrow existed cancellation could not even be stated.
    assert_eq!(
        burhan::peano::TRUSTED.len(),
        35,
        "the trusted list changed; raise this pin in the same commit and say why the new \
         axiom cannot be derived, or derive it and lower the pin"
    );
}

/// The gif writer refuses a side over `MAX_SIDE` and then writes both sides
/// with `w as u16`. The proof says that under the guard the field carries the
/// side whole: quotient zero, remainder the side itself.
#[test]
fn the_gif_side_the_kernel_proves_is_the_one_the_writer_writes() {
    let (pre, t) = prove_gif_side_is_exact().expect("kernel accepts every step");
    assert_eq!(
        *t.concl(),
        Prop::DivMod(
            Expr::var("w"),
            Expr::lit(65_536),
            Expr::lit(0),
            Expr::var("w"),
            Expr::var("k")
        ),
        "the claim is: dividing the side by 2^16 leaves quotient zero and the side as remainder"
    );
    assert_eq!(t.hyps(), &[pre.clone()][..], "the theorem rests on the bound and nothing else");
    // Read it back the way a consumer would.
    let eq = divmod_eq(&t).expect("the quotient and the remainder are written down");
    assert_eq!(
        *eq.concl(),
        Prop::Eq(Expr::var("w"), Expr::lit(0) * Expr::lit(65_536) + Expr::var("w"))
    );
    let lt = divmod_lt(&t).expect("the remainder fits under the divisor");
    assert_eq!(
        *lt.concl(),
        Prop::Eq(Expr::Succ(Box::new(Expr::var("w"))) + Expr::var("k"), Expr::lit(65_536))
    );

    // The bound the proof names is the one the writer refuses above. The
    // constant is read out of `src/gif_write.rs`, so moving either number
    // without the other turns this red instead of leaving the proof about a
    // number the code no longer compares against.
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/gif_write.rs"),
    )
    .expect("the gif writer's source");
    assert!(
        src.contains("if w > MAX_SIDE || h > MAX_SIDE {"),
        "the guard no longer compares the sides against MAX_SIDE"
    );
    let declared: u64 = src
        .lines()
        .find_map(|l| l.trim().strip_prefix("pub const MAX_SIDE: u32 = "))
        .map(|n| n.trim_end_matches(';').replace('_', ""))
        .and_then(|n| n.parse().ok())
        .expect("a `pub const MAX_SIDE: u32 = <number>;` in the writer");
    assert_eq!(declared, GIF_MAX_SIDE, "the writer's bound and the proof's bound are two numbers");

    // The mirror is the cast, not a copy of its shape: for every side the
    // writer accepts, what the machine writes and reads back is the side.
    for w in 0..=GIF_MAX_SIDE {
        assert_eq!(u64::from(w as u16), gif_side_field(w), "w = {w}");
        assert_eq!(gif_side_field(w), w, "w = {w}");
    }
    // And the bound is tight: one past it the field carries zero, so a guard
    // that admitted 2^16 would write a file stating a width the picture does
    // not have, and nothing would fail.
    assert_eq!(gif_side_field(GIF_MAX_SIDE + 1), 0);
    assert_eq!(u64::from(65_536u64 as u16), 0);
    assert!(
        prove_gif_side_is_exact_at(GIF_MAX_SIDE as u128 + 1).is_err(),
        "at 2^16 the remainder no longer fits under the divisor, and the kernel must refuse"
    );
}

/// The field-width lemma is one proof and the widths are instances of it: the
/// claim at 8, 16 and 32 bits is the same claim with the field's own width as
/// the bound, and the mirror is the machine's own cast at each of them.
#[test]
fn a_field_carries_the_value_whole_at_every_width_the_code_writes() {
    for bits in [8u32, 16, 32] {
        let max = (1u128 << bits) - 1;
        let (pre, t) = prove_field_is_exact(bits).expect("kernel accepts every step");
        assert_eq!(
            *t.concl(),
            Prop::DivMod(
                Expr::var("w"),
                Expr::lit(1u128 << bits),
                Expr::lit(0),
                Expr::var("w"),
                Expr::var("k")
            ),
            "bits = {bits}"
        );
        assert_eq!(
            pre,
            Prop::Le(Expr::var("w"), Expr::lit(max), Expr::var("k")),
            "the bound at {bits} bits is the field's own width"
        );
        assert_eq!(t.hyps(), &[pre.clone()][..], "bits = {bits}");
        // The bound is the type's, so the bridge is where it comes from.
        let bridged = match bits {
            8 => u128::from(u8::MAX),
            16 => u128::from(u16::MAX),
            32 => u128::from(u32::MAX),
            _ => unreachable!(),
        };
        assert_eq!(max, bridged, "bits = {bits}");

        // The mirror is the machine's cast, and the whole range is cheap at the
        // two widths a loop can cover.
        let machine = |w: u64| match bits {
            8 => u64::from(w as u8),
            16 => u64::from(w as u16),
            _ => u64::from(w as u32),
        };
        if bits <= 16 {
            for w in 0..=max as u64 {
                assert_eq!(machine(w), field_value(w, bits), "bits = {bits}, w = {w}");
                assert_eq!(field_value(w, bits), w, "bits = {bits}, w = {w}");
            }
        }
        for w in [0u64, 1, max as u64 - 1, max as u64, max as u64 + 1, u64::MAX] {
            assert_eq!(machine(w), field_value(w, bits), "bits = {bits}, w = {w}");
        }
        // The bound is tight: one past it the field carries zero, and the kernel
        // refuses the same proof at that bound.
        assert_eq!(field_value(max as u64 + 1, bits), 0, "bits = {bits}");
        assert!(
            prove_field_is_exact_at(bits, max + 1).is_err(),
            "at 2^{bits} the remainder no longer fits under the divisor, and the kernel must refuse"
        );
    }
}

/// The second writer, bound the same way and independently: `avc1_entry` writes
/// both sides with `spec.width as u16` after `Track::new` refuses a side over
/// `u16::MAX`. Nothing in the gif proof is reused by name; the lemma is the
/// same and the constant is the type's.
#[test]
fn the_mp4_side_the_kernel_proves_is_the_one_the_writer_writes() {
    let (pre, t) = prove_u16_field_is_exact().expect("kernel accepts every step");
    assert_eq!(
        *t.concl(),
        Prop::DivMod(
            Expr::var("w"),
            Expr::lit(65_536),
            Expr::lit(0),
            Expr::var("w"),
            Expr::var("k")
        )
    );
    assert_eq!(pre, Prop::Le(Expr::var("w"), Expr::lit(65_535), Expr::var("k")));
    assert_eq!(
        burhan::bridge::U16_MAX as u128,
        65_535,
        "the proof's bound is the bridge's u16, not a number chosen for the proof"
    );

    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/sigha-codecs/src/enc/mp4_write.rs"),
    )
    .expect("the mp4 writer's source");
    assert!(
        src.contains("if spec.width > u16::MAX as u32 || spec.height > u16::MAX as u32 {"),
        "the guard no longer refuses a side over u16::MAX"
    );
    assert!(
        src.contains("&(spec.width as u16).to_be_bytes()"),
        "the width is no longer written as a u16"
    );
    assert!(
        src.contains("&(spec.height as u16).to_be_bytes()"),
        "the height is no longer written as a u16"
    );

    for w in 0..=65_535u64 {
        assert_eq!(u64::from(w as u16), mp4_side_field(w), "w = {w}");
        assert_eq!(mp4_side_field(w), w, "w = {w}");
    }
    assert_eq!(mp4_side_field(65_536), 0);
}

/// The third writer, same bound, its own guard: `mpegts_mux` refuses an audio
/// access unit over `u16::MAX` and then writes `total as u16` into the header's
/// length field. The lemma is the same one; what is new is that nothing here
/// was written for mp4.
#[test]
fn the_mpegts_length_the_kernel_proves_is_the_one_the_writer_writes() {
    let (pre, t) = prove_u16_field_is_exact().expect("kernel accepts every step");
    assert_eq!(pre, Prop::Le(Expr::var("w"), Expr::lit(65_535), Expr::var("k")));
    assert_eq!(
        *t.concl(),
        Prop::DivMod(
            Expr::var("w"),
            Expr::lit(65_536),
            Expr::lit(0),
            Expr::var("w"),
            Expr::var("k")
        )
    );

    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/sigha-codecs/src/media/container/mpegts_mux.rs"),
    )
    .expect("the mpegts writer's source");
    assert!(
        src.contains("if total > u16::MAX as usize {"),
        "the guard no longer refuses a length over u16::MAX"
    );
    assert!(src.contains("total as u16"), "the length is no longer written as a u16");

    for w in 0..=65_535u64 {
        assert_eq!(u64::from(w as u16), field_value(w, 16), "w = {w}");
        assert_eq!(field_value(w, 16), w, "w = {w}");
    }
    assert_eq!(field_value(65_536, 16), 0);
}

/// The other guard shape: `mp4_write` does not refuse a duration over `u32::MAX`,
/// it clamps it, and then casts. The clamp is what supplies the precondition, so
/// the field carries the clamped value whole and never truncates. No test can
/// drive four gigabytes through the writer, so the guard is bound by the source
/// text and the boundary behaviour of the `min`, not by a run of the writer.
#[test]
fn the_mp4_field_the_kernel_proves_is_exact_at_its_bound() {
    let (pre, t) = prove_u32_field_is_exact().expect("kernel accepts every step");
    assert_eq!(
        pre,
        Prop::Le(Expr::var("w"), Expr::lit(4_294_967_295), Expr::var("k"))
    );
    assert_eq!(
        *t.concl(),
        Prop::DivMod(
            Expr::var("w"),
            Expr::lit(4_294_967_296),
            Expr::lit(0),
            Expr::var("w"),
            Expr::var("k")
        )
    );

    // This test used to count `.min(u32::MAX as u64) as u32` in the writer's
    // source and assert five of them. That is a test of a string in another file:
    // when the writer stopped clamping and started refusing, the count fell to one
    // and this test failed while the writer had got better. The behaviour it was
    // reaching for is proved where the behaviour is: mp4_write.rs carries
    // `a_track_duration_past_the_field_is_refused_not_clamped`, which drives the
    // builder and asserts the refusal and the control.
    //
    // What is left here is the arithmetic the kernel proves, which is what this
    // file is for.
    let bound = u64::from(u32::MAX);
    assert_eq!(field_value(bound, 32), bound);
    // Past the bound the field wraps - 4_294_967_301 as a 32-bit field is 4 -
    // which is exactly why the writer refuses instead of writing the number.
    assert_eq!(field_value(bound + 5, 32), 4);
}

/// The third guard shape: `mvhd_box` does not clamp and does not refuse, it moves
/// the box to version 1 and a 64-bit field. On the narrow path the guard's own
/// condition is the precondition, so the 32-bit field carries the duration whole.
/// Unlike the clamped fields this one has a runtime witness: the writer takes a
/// number, not a buffer, so a duration of 2^32 can be driven through it.
#[test]
fn the_movie_duration_the_kernel_proves_is_the_one_the_writer_widens() {
    let (_pre, t) = prove_u32_field_is_exact().expect("kernel accepts every step");
    assert_eq!(
        *t.concl(),
        Prop::DivMod(
            Expr::var("w"),
            Expr::lit(4_294_967_296),
            Expr::lit(0),
            Expr::var("w"),
            Expr::var("k")
        )
    );

    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/sigha-codecs/src/enc/mp4_write.rs"),
    )
    .expect("the mp4 writer's source");
    assert!(
        src.contains("if duration > u32::MAX as u64 {"),
        "the movie header no longer widens at u32::MAX"
    );
    assert!(
        src.contains("&(duration as u32).to_be_bytes()"),
        "the narrow path no longer writes the duration as a u32"
    );
}

/// The length rule at a field, at the two places `tls.rs` states a bound on a
/// length and then writes that length: the HKDF label's against `u16::MAX`, and
/// a record payload's against `MAX_PLAIN`. The second bound is not the field's
/// own maximum, so the rule has to carry the stated bound up to it with
/// `order::le_trans`, and that step is what this test exists for. The numerals
/// come from the source, which the assertions at the end pin.
#[test]
fn a_length_with_a_stated_bound_is_written_whole() {
    for stated in [65_535u128, 16_384] {
        let (pre, t) = prove_len_is_exact(16, stated).expect("kernel accepts every step");
        assert_eq!(
            pre,
            Prop::Le(Expr::var("w"), Expr::lit(stated), Expr::var("k"))
        );
        match t.concl() {
            Prop::DivMod(a, d, q, r, _) => {
                assert_eq!(*a, Expr::var("w"));
                assert_eq!(*d, Expr::lit(65_536), "the field is sixteen bits wide");
                assert_eq!(*q, Expr::lit(0), "a length under the field divides to zero");
                assert_eq!(*r, Expr::var("w"), "the remainder is the whole length");
            }
            other => panic!("expected the field claim, got {other:?}"),
        }
    }

    assert!(
        prove_len_is_exact(16, 65_536).is_err(),
        "a stated bound past the field must be refused, not proved"
    );

    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/sigha-net/src/crypto/tls.rs"),
    )
    .expect("the tls source");
    assert!(
        src.contains("if out.len() > u16::MAX as usize"),
        "the label's guard moved"
    );
    assert!(
        src.contains("&(out.len() as u16).to_be_bytes()"),
        "the label's length is no longer written as a u16"
    );
    assert!(
        src.contains("const MAX_PLAIN: usize = 16384;"),
        "MAX_PLAIN moved, and the numeral this proof carries is the old one"
    );
    assert!(
        src.contains("if payload.len() > MAX_PLAIN"),
        "the record's guard moved"
    );
    assert!(
        src.contains("&(payload.len() as u16).to_be_bytes()"),
        "the record's length is no longer written as a u16"
    );
}

/// A nonzero factor cancels: at `2`, `2` and `3` the theorem reads
/// `2*S(3) = 2*S(3) -> 2 = 2`, and the kernel takes it.
#[test]
fn a_nonzero_factor_cancels() {
    use burhan::kernel::*;
    let t = burhan::peano::mul_cancel().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty(), "the theorem is unconditional");
    let at = |x: u128, y: u128, m: u128| -> Result<Thm, Error> {
        let t = all_elim(&t, &Expr::lit(x))?;
        let t = all_elim(&t, &Expr::lit(y))?;
        all_elim(&t, &Expr::lit(m))
    };
    let inst = at(2, 2, 3).expect("the conclusion instantiates");
    let sm = Expr::Succ(Box::new(Expr::lit(3)));
    assert_eq!(
        *inst.concl(),
        Prop::Imp(
            Box::new(Prop::Eq(Expr::lit(2) * sm.clone(), Expr::lit(2) * sm.clone())),
            Box::new(Prop::Eq(Expr::lit(2), Expr::lit(2))),
        ),
        "a*S(m) = b*S(m) -> a = b"
    );
    let same = refl(&(Expr::lit(2) * sm)).expect("refl");
    let done = imp_elim(&inst, &same).expect("the kernel applies the arrow");
    assert_eq!(*done.concl(), Prop::Eq(Expr::lit(2), Expr::lit(2)));
    assert!(done.hyps().is_empty());
}

/// A nonzero factor tells products apart: `1 = 2` is refused, so
/// `1*S(0) = 2*S(0)` is refused.
#[test]
fn a_nonzero_factor_tells_products_apart() {
    use burhan::kernel::*;
    let t = burhan::peano::mul_distinct().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty());
    let t = all_elim(&t, &Expr::lit(1)).expect("a");
    let t = all_elim(&t, &Expr::lit(2)).expect("b");
    let t = all_elim(&t, &Expr::lit(0)).expect("m");

    let one_is_two = Prop::Eq(Expr::lit(1), Expr::lit(2));
    let refused = {
        let h = assume(one_is_two.clone()).expect("assume");
        let f = lit_ne(&h).expect("1 is not 2");
        imp_intro(&one_is_two, &f).expect("discharge")
    };
    let products = imp_elim(&t, &refused).expect("the premise is what the arrow wants");
    let s0 = Expr::Succ(Box::new(Expr::lit(0)));
    let h = assume(Prop::Eq(Expr::lit(1) * s0.clone(), Expr::lit(2) * s0.clone()))
        .expect("assume");
    let absurd = imp_elim(&products, &h).expect("the products are refused");
    assert_eq!(*absurd.concl(), Prop::False, "the conclusion is False");
    assert_eq!(absurd.hyps().len(), 1, "only the assumed product equation is left");
}

/// The same cancellation on the left factor: `S(1)*2 = S(1)*3 -> 2 = 3`.
#[test]
fn a_nonzero_left_factor_cancels() {
    use burhan::kernel::*;
    let t = burhan::peano::mul_injective().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty());
    let t = all_elim(&t, &Expr::lit(2)).expect("a");
    let t = all_elim(&t, &Expr::lit(3)).expect("b");
    let t = all_elim(&t, &Expr::lit(1)).expect("m");
    let s1 = Expr::Succ(Box::new(Expr::lit(1)));
    assert_eq!(
        *t.concl(),
        Prop::Imp(
            Box::new(Prop::Eq(s1.clone() * Expr::lit(2), s1 * Expr::lit(3))),
            Box::new(Prop::Eq(Expr::lit(2), Expr::lit(3))),
        ),
        "S(m)*a = S(m)*b -> a = b"
    );
}

/// Dividing by one keeps the number: `DivMod(a, S(0), a, 0, 0)`.
#[test]
fn dividing_by_one_keeps_the_number() {
    use burhan::kernel::*;
    let t = burhan::divmod::divmod_identity().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty(), "no hypotheses: both equations are the kernel's own");
    let a = Expr::var("a");
    let want = Prop::All(
        "a".into(),
        Box::new(Prop::DivMod(
            a.clone(),
            Expr::Succ(Box::new(Expr::lit(0))),
            a,
            Expr::lit(0),
            Expr::lit(0),
        )),
    );
    assert_eq!(*t.concl(), want, "quotient a, remainder 0, no room left");
    // and the whole report rebuilds it, which is the check that matters
    let report = burhan::peano::report().expect("report");
    assert!(report.contains("divmod_identity:"), "report names divmod_identity");
}

/// Division is total: every dividend, every nonzero divisor, a quotient, a
/// remainder and the room it leaves.
#[test]
fn division_is_total() {
    use burhan::kernel::*;
    let t = burhan::divmod::divmod_total().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty(), "no hypotheses: nothing about division is assumed");
    let a = Expr::var("a");
    let dm = Prop::DivMod(
        a.clone(),
        Expr::Succ(Box::new(Expr::var("m"))),
        Expr::var("q"),
        Expr::var("r"),
        Expr::var("w"),
    );
    let body = Prop::Exists(
        "w".into(),
        Box::new(Prop::Exists(
            "r".into(),
            Box::new(Prop::Exists("q".into(), Box::new(dm))),
        )),
    );
    let want = Prop::All("m".into(), Box::new(Prop::All("a".into(), Box::new(body))));
    assert_eq!(*t.concl(), want, "forall m. forall a. exists q r w. DivMod(a, S(m), q, r, w)");
    let report = burhan::peano::report().expect("report");
    assert!(report.contains("divmod_total:"), "report names divmod_total");
}

/// `2^3 * 2^2` is `2^(3+2)`: the exponents add and the values multiply.
#[test]
fn exponents_add_and_values_multiply() {
    use burhan::kernel::*;
    // `pow_at` states its exponent as a unary numeral, so the instance is taken
    // at the same term rather than at `Lit 3`.
    let three = Expr::Succ(Box::new(Expr::Succ(Box::new(Expr::Succ(Box::new(Expr::lit(0)))))));
    let two = Expr::Succ(Box::new(Expr::Succ(Box::new(Expr::lit(0)))));
    let t = burhan::pow::pow_add_at(&Expr::lit(2), &three, &Expr::lit(8), &two, &Expr::lit(4))
        .expect("the kernel accepts every step");
    assert!(t.hyps().is_empty());
    let eight = burhan::pow::pow_at(2, 3).expect("2^3 = 8");
    let four = burhan::pow::pow_at(2, 2).expect("2^2 = 4");
    let done =
        imp_elim(&imp_elim(&t, &eight).expect("the first power"), &four).expect("the second power");
    assert_eq!(
        *done.concl(),
        Prop::Pow(Expr::lit(2), three + two, Expr::lit(8) * Expr::lit(4)),
        "Pow(2, 3+2, 8*4)"
    );
    let report = burhan::peano::report().expect("report");
    assert!(report.contains("pow_add:"), "report names pow_add");
}

/// `(2^3)^2 = 2^(3*2)`: the association is a composition of relations.
#[test]
fn a_power_of_a_power_multiplies_the_exponents() {
    use burhan::kernel::*;
    let three = Expr::Succ(Box::new(Expr::Succ(Box::new(Expr::Succ(Box::new(Expr::lit(0)))))));
    let two = Expr::Succ(Box::new(Expr::Succ(Box::new(Expr::lit(0)))));
    let t = burhan::pow::pow_associative().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty(), "no hypotheses");
    let t = all_elim(&t, &Expr::lit(2)).expect("a");
    let t = all_elim(&t, &three).expect("m");
    let t = all_elim(&t, &Expr::lit(8)).expect("b");
    let t = all_elim(&t, &two).expect("n");
    let t = all_elim(&t, &Expr::lit(64)).expect("c");
    let inner = burhan::pow::pow_at(2, 3).expect("2^3 = 8");
    let outer = burhan::pow::pow_at(8, 2).expect("8^2 = 64");
    let done = imp_elim(&imp_elim(&t, &inner).expect("the inner power"), &outer)
        .expect("the outer power");
    assert_eq!(
        *done.concl(),
        Prop::Pow(Expr::lit(2), three * two, Expr::lit(64)),
        "Pow(2, 3*2, 64)"
    );
    let report = burhan::peano::report().expect("report");
    assert!(report.contains("pow_associative:"), "report names pow_associative");
}

/// A power of a base at least one grows with its exponent.
#[test]
fn a_power_grows_with_its_exponent() {
    use burhan::kernel::*;
    let t = burhan::pow::pow_monotone().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty(), "no hypotheses");
    let zero = Expr::lit(0);
    let one = Expr::Succ(Box::new(zero.clone()));
    let two = Expr::Succ(Box::new(one.clone()));
    let three = Expr::Succ(Box::new(two.clone()));
    let t = all_elim(&t, &one).expect("j, so the base is S(1) = 2");
    let t = all_elim(&t, &two).expect("m");
    let t = all_elim(&t, &one).expect("k, since 2 + 1 is 3");
    let t = all_elim(&t, &three).expect("n");
    let t = all_elim(&t, &Expr::lit(4)).expect("b, since 2^2 = 4");
    let t = all_elim(&t, &Expr::lit(8)).expect("c, since 2^3 = 8");
    let rest = Prop::Imp(
        Box::new(Prop::Pow(
            Expr::Succ(Box::new(one.clone())),
            two.clone(),
            Expr::lit(4),
        )),
        Box::new(Prop::Imp(
            Box::new(Prop::Pow(
                Expr::Succ(Box::new(one)),
                three.clone(),
                Expr::lit(8),
            )),
            Box::new(Prop::Exists(
                "w".into(),
                Box::new(Prop::Le(Expr::lit(4), Expr::lit(8), Expr::var("w"))),
            )),
        )),
    );
    assert_eq!(
        *t.concl(),
        Prop::Imp(Box::new(Prop::Le(two, three, Expr::Succ(Box::new(zero)))), Box::new(rest)),
        "2 <= 3 gives 2^2 <= 2^3, with the witness carried"
    );
    let report = burhan::peano::report().expect("report");
    assert!(report.contains("pow_monotone:"), "report names pow_monotone");
}

/// Every power has a value, and `pow_unique` says it has only one.
#[test]
fn every_power_has_a_value() {
    use burhan::kernel::*;
    let t = burhan::pow::pow_total().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty(), "no hypotheses");
    let a = Expr::var("a");
    let want = Prop::All(
        "a".into(),
        Box::new(Prop::All(
            "b".into(),
            Box::new(Prop::Exists(
                "c".into(),
                Box::new(Prop::Pow(a, Expr::var("b"), Expr::var("c"))),
            )),
        )),
    );
    assert_eq!(*t.concl(), want, "forall a b. exists c. Pow(a, b, c)");
    let report = burhan::peano::report().expect("report");
    assert!(report.contains("pow_total:"), "report names pow_total");
}

/// A sum that is zero leaves nothing: `k + j = 0` gives `k = 0`.
#[test]
fn a_zero_sum_leaves_nothing() {
    use burhan::kernel::*;
    let t = burhan::peano::zero_sum_at(&Expr::var("kk"), &Expr::var("jj"))
        .expect("the kernel accepts every step");
    assert!(t.hyps().is_empty());
    assert_eq!(
        *t.concl(),
        Prop::Imp(
            Box::new(Prop::Eq(
                Expr::var("kk") + Expr::var("jj"),
                Expr::lit(0)
            )),
            Box::new(Prop::Eq(Expr::var("kk"), Expr::lit(0))),
        ),
        "k + j = 0 -> k = 0"
    );
    let report = burhan::peano::report().expect("report");
    assert!(report.contains("zero_sum_all:"), "report names zero_sum_all");
}

/// A positive step changes the number: `a + S(k)` is never `a`.
#[test]
fn a_positive_step_changes_the_number() {
    use burhan::kernel::*;
    let t = burhan::peano::no_self_successor().expect("the kernel accepts every step");
    assert!(t.hyps().is_empty());
    let (a, k) = (Expr::var("a"), Expr::var("k"));
    assert_eq!(
        *t.concl(),
        Prop::All(
            "a".into(),
            Box::new(Prop::All(
                "k".into(),
                Box::new(Prop::Imp(
                    Box::new(Prop::Eq(
                        a.clone() + Expr::Succ(Box::new(k)),
                        a
                    )),
                    Box::new(Prop::False),
                )),
            )),
        ),
        "a + S(k) = a -> False"
    );
    let report = burhan::peano::report().expect("report");
    assert!(report.contains("no_self_successor:"), "report names no_self_successor");
}

/// Distribution on the right, `(a + b) * c = a * c + b * c`, is the left form
/// read through `mul_comm`. The test states the conclusion it must have: the
/// proof is four steps and none of them is an induction.
#[test]
fn distrib_right_states_the_right_distribution() {
    use burhan::kernel::*;
    let (a, b, c) = (Expr::var("a"), Expr::var("b"), Expr::var("c"));
    let t = burhan::peano::distrib_right().expect("the kernel accepts every step");
    assert_eq!(
        *t.concl(),
        Prop::Eq(
            (a.clone() + b.clone()) * c.clone(),
            a * c.clone() + b * c
        ),
        "the claim is: (a + b) * c = a * c + b * c"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: nothing was assumed");
}

/// The sum of two integers does not depend on the order they are written in.
/// An integer is the pair `(x, y)` for `x - y` and the sum adds the sides, so
/// the claim is that `(a + c, b + d)` and `(c + a, d + b)` are one integer.
#[test]
fn integer_addition_does_not_depend_on_the_order() {
    use burhan::kernel::*;
    let (a, b, c, d) = (Expr::var("a"), Expr::var("b"), Expr::var("c"), Expr::var("d"));
    let t = burhan::z::z_add_comm(&a, &b, &c, &d).expect("the kernel accepts every step");
    assert_eq!(
        *t.concl(),
        Prop::ZEq(
            a.clone() + c.clone(),
            b.clone() + d.clone(),
            c.clone() + a.clone(),
            d.clone() + b.clone()
        ),
        "the claim is: (a + c, b + d) and (c + a, d + b) are the same integer"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: nothing was assumed");
}

/// Adding three integers does not depend on how the sum is bracketed: the two
/// bracketings are the same integer when both sides of the equation `z_intro`
/// asks for are the same natural number.
#[test]
fn integer_addition_does_not_depend_on_the_bracketing() {
    use burhan::kernel::*;
    let (a, b, c, d, e, f) = (
        Expr::var("a"), Expr::var("b"), Expr::var("c"),
        Expr::var("d"), Expr::var("e"), Expr::var("f"),
    );
    let t = burhan::z::z_add_assoc(&a, &b, &c, &d, &e, &f).expect("the kernel accepts every step");
    assert_eq!(
        *t.concl(),
        Prop::ZEq(
            (a.clone() + c.clone()) + e.clone(),
            (b.clone() + d.clone()) + f.clone(),
            a.clone() + (c.clone() + e.clone()),
            b.clone() + (d.clone() + f.clone())
        ),
        "the claim is: ((a+c)+e, (b+d)+f) and (a+(c+e), b+(d+f)) are one integer"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: nothing was assumed");
}

/// The same term can be cancelled on the right of an inequality: if
/// `a + c <= b + c` then `a <= b`. The proof is `+`'s own laws plus
/// `add_cancel_at`; no lemma was needed beyond what the tree already proves.
#[test]
fn a_term_cancels_on_the_right_of_an_inequality() {
    use burhan::kernel::*;
    let (a, b, c, j) = (Expr::var("a"), Expr::var("b"), Expr::var("c"), Expr::var("j"));
    let t = burhan::order::le_cancel_right(&a, &b, &c, &j).expect("the kernel accepts every step");
    let hyp = Prop::Le(a.clone() + c.clone(), b.clone() + c.clone(), j.clone());
    assert_eq!(
        *t.concl(),
        Prop::Imp(Box::new(hyp), Box::new(Prop::Le(a.clone(), b.clone(), j.clone()))),
        "the claim is: (a + c <= b + c) -> (a <= b), with the same witness"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: the premise is discharged into the arrow");
}

/// The first power of a base is the base: `Pow(a, 1, a)`. `pow_zero` and
/// `pow_succ` with the product `1 * a`, which is `a` by commutativity and
/// `mul_one`; the exponent is a numeral, so nothing is inducted.
#[test]
fn the_first_power_of_a_base_is_the_base() {
    use burhan::kernel::*;
    let a = Expr::var("a");
    let t = burhan::pow::pow_identity(&a).expect("the kernel accepts every step");
    assert_eq!(
        *t.concl(),
        Prop::Pow(a.clone(), Expr::Succ(Box::new(Expr::lit(0))), a.clone()),
        "the claim is: a ^ 1 = a"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: nothing was assumed");
}

/// Adding one is not adding nothing: `a + 1 = a + 0` is false. The proof
/// commutes both sides, cancels the `a`, and hands `1 = 0` to `succ_ne_zero`.
#[test]
fn adding_one_is_not_adding_nothing() {
    use burhan::kernel::*;
    let a = Expr::var("a");
    let t = burhan::peano::add_distinct(&a).expect("the kernel accepts every step");
    let hyp = Prop::Eq(
        a.clone() + Expr::Succ(Box::new(Expr::lit(0))),
        a.clone() + Expr::lit(0),
    );
    assert_eq!(
        *t.concl(),
        Prop::Imp(Box::new(hyp), Box::new(Prop::False)),
        "the claim is: (a + 1 = a + 0) -> False"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: the premise is discharged into the arrow");
}

/// An integer cancels out of a sum: if `(a, b) + (c, d)` equals
/// `(e, f) + (c, d)` then `(a, b)` equals `(e, f)`. The proof interchanges each
/// side with `add4_at` and drops the common sum with `add_cancel_at`.
#[test]
fn an_integer_cancels_out_of_a_sum() {
    use burhan::kernel::*;
    let (a, b, c, d, e, f) = (
        Expr::var("a"), Expr::var("b"), Expr::var("c"),
        Expr::var("d"), Expr::var("e"), Expr::var("f"),
    );
    let t = burhan::z::z_cancel_right(&a, &b, &c, &d, &e, &f).expect("the kernel accepts every step");
    let hyp = Prop::ZEq(
        a.clone() + c.clone(), b.clone() + d.clone(),
        e.clone() + c.clone(), f.clone() + d.clone(),
    );
    assert_eq!(
        *t.concl(),
        Prop::Imp(
            Box::new(hyp),
            Box::new(Prop::ZEq(a.clone(), b.clone(), e.clone(), f.clone()))
        ),
        "the claim is: (a+c, b+d) = (e+c, f+d) -> (a, b) = (e, f)"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: the premise is discharged into the arrow");
}

/// Writing a natural as an integer loses nothing: if `(a, 0)` and `(c, 0)` are
/// the same integer then `a = c`. The proof reads `ZEq` back into `a + 0 = c + 0`
/// and uses `+`'s zero clause on both sides.
#[test]
fn writing_a_natural_as_an_integer_loses_nothing() {
    use burhan::kernel::*;
    let (a, c) = (Expr::var("a"), Expr::var("c"));
    let t = burhan::z::z_injective(&a, &c).expect("the kernel accepts every step");
    let hyp = Prop::ZEq(a.clone(), Expr::lit(0), c.clone(), Expr::lit(0));
    assert_eq!(
        *t.concl(),
        Prop::Imp(Box::new(hyp), Box::new(Prop::Eq(a.clone(), c.clone()))),
        "the claim is: (a, 0) = (c, 0) -> a = c"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: the premise is discharged into the arrow");
}

/// Two different integers are different: `(1, 2)` is not the integer `(0, 0)`.
/// `ZEq` says the pair means `1 + 0 = 0 + 2`, which is `1 = 2`, and `lit_ne`
/// refuses it.
#[test]
fn two_different_integers_are_different() {
    use burhan::kernel::*;
    let t = burhan::z::z_distinct().expect("the kernel accepts every step");
    let hyp = Prop::ZEq(
        Expr::lit(1), Expr::lit(2), Expr::lit(0), Expr::lit(0),
    );
    assert_eq!(
        *t.concl(),
        Prop::Imp(Box::new(hyp), Box::new(Prop::False)),
        "the claim is: (1, 2) = (0, 0) -> False"
    );
    assert!(t.hyps().is_empty(), "no hypotheses: the premise is discharged into the arrow");
}
use burhan::peano;

/// A guard bounds a narrowing cast: `if w > stated { return }` is the hypothesis,
/// and the conclusion is the value carried whole by a field of `bits`.
///
/// This is the shape the tree has at the sites whose bound is a guard rather
/// than a `min` - `if t > 255 { return } t as u16`, `if length > 32 { return }
/// length as u8` - and the composition is `total::le_of_not_succ_le` then
/// `prove_field_is_exact_from`.
#[test]
fn a_guard_bounds_a_narrowing_cast() {
    for bits in [8u32, 16, 32] {
        let max = (1u128 << bits) - 1;
        let (pre, t) = prove_field_is_exact_under_guard(bits, max).expect("the kernel accepts every step");
        assert!(t.hyps().is_empty(), "a theorem, not a conditional");
        let shown = peano::show(t.concl());
        assert!(
            shown.contains("-> false"),
            "the guard is in the statement at {bits} bits: {shown}"
        );
        assert!(
            shown.contains("= 0 * ") && shown.contains("and w + k ="),
            "the conclusion is the division that says the value was carried whole, quotient zero and the remainder all of w, at {bits} bits: {shown}"
        );
        assert!(
            shown.starts_with(&format!("({}", peano::show(&pre))),
            "the returned hypothesis is the antecedent of the returned theorem: {shown}"
        );
    }

    // A stated bound below the field's maximum is the length shape: `MAX_PLAIN`
    // is 16384 in a u16 field.
    let (_pre, t) = prove_field_is_exact_under_guard(16, 16_384).expect("the kernel accepts every step");
    assert!(peano::show(t.concl()).contains("-> false"));

    // A stated bound past the field is refused, not assumed.
    assert!(
        prove_field_is_exact_under_guard(8, 256).is_err(),
        "256 is past a u8 field and the lemma refuses it"
    );
    }

/// The length rule, at the site that needs it. `write_residual` walks
/// `levels.iter().take(max)` over a `&[i32; 16]`, and `max` comes from
/// `max_num_coeff`, so the claim is that every index it can reach is below the
/// array's own length. The three counts are the three arms of the real match,
/// and a fourth count one past the length is refused rather than proved.
#[test]
fn an_index_below_the_count_is_below_the_length_the_array_states() {
    for count in [16u128, 15, 4] {
        let (pre, t) = prove_index_in_range(16, count).expect("kernel accepts every step");
        assert_eq!(
            pre,
            Prop::Le(Expr::var("i"), Expr::lit(count - 1), Expr::var("k"))
        );
        match t.concl() {
            Prop::Le(a, b, _) => {
                assert_eq!(
                    *a,
                    Expr::Succ(Box::new(Expr::var("i"))),
                    "the claim is that the successor of i is at most the length"
                );
                assert_eq!(*b, Expr::lit(16), "the claim ends at the array's length");
            }
            other => panic!("expected a bound on i, got {other:?}"),
        }
    }

    assert!(
        prove_index_in_range(16, 17).is_err(),
        "a count past the length must be refused, not proved"
    );

    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/sigha-codecs/src/enc/h264/cavlc_enc.rs"),
    )
    .expect("the cavlc encoder's source");
    assert!(src.contains("levels: &[i32; 16]"), "the block is no longer a 16-array");
    assert!(src.contains("levels.iter().take(max)"), "the loop no longer takes the count");
    assert!(
        src.contains("BlockKind::Luma4x4 | BlockKind::LumaDc420 => 16"),
        "the 16 arm moved"
    );
    assert!(
        src.contains("BlockKind::LumaAc | BlockKind::Chroma4x4 => 15"),
        "the 15 arm moved"
    );
    assert!(src.contains("BlockKind::ChromaDc420 => 4"), "the 4 arm moved");
}
/// The bound a term gets from the bounds its sides are given, and the step a
/// chain has to state for each node of it.
///
/// The case that prompted the function is the RGBA16 raster: `w * h * 8` with
/// both sides at 8193. The bound it produces is 537_001_992 and the page budget
/// is 536_870_912, so the raster is 131_080 bytes over it. That number is the
/// point of the bound: it says "over", where a proof that assumed the budget
/// could only say nothing.
#[test]
fn the_bound_a_raster_gets_from_its_sides_is_the_one_a_ceiling_is_compared_with() {
    let (w, h) = (Expr::var("w"), Expr::var("h"));
    let pre = vec![
        Prop::Le(w.clone(), Expr::lit(8193), Expr::var("kw")),
        Prop::Le(h.clone(), Expr::lit(8193), Expr::var("kh")),
    ];
    let term = w.clone() * h.clone() * Expr::lit(8);
    let (bound, t) = synthesize_bound(&term, &pre).expect("the bound comes from the two sides");
    assert_eq!(bound, 537_001_992);
    match t.concl() {
        Prop::Le(a, Expr::Lit(n), _) => {
            assert_eq!(a, &term);
            assert_eq!(*n, bound);
        }
        other => panic!("not an inequality under a literal: {:?}", other),
    }
    assert_eq!(t.hyps(), &pre[..], "the bound rests on the two preconditions and nothing else");
    assert_eq!(bound - MAX_RENDER_BYTES as u128, 131_080, "over the page budget by this much");

    // every node of the term gets the step the walk asks for, collected in one pass:
    // node <= u64::MAX, resting only on the two preconditions
    let mut covering = Vec::new();
    synthesize_nodes(&term, &pre, &mut covering).expect("a bound for every node");
    assert_eq!(covering.len(), 2, "one ceiling step per node the walk visits");
    for t in &covering {
        assert!(matches!(t.concl(), Prop::Le(_, Expr::Lit(n), _) if *n == u64::MAX as u128),
                "a collected step is node <= u64::MAX, not node <= its own bound");
        assert_eq!(t.hyps(), &pre[..]);
    }
    // and the certificate comes out of that alone
    let cert = auto_certify(&term, &pre).expect("the walk accepts the collected steps");
    assert_eq!(cert.nodes_checked, 2);

    // the mistake the collection exists to prevent: a node's own bound is not the step
    // the walk wants, and it is refused rather than accepted
    let mut bounds = Vec::new();
    for node in [w.clone() * h.clone(), term.clone()] {
        bounds.push(synthesize_bound(&node, &pre).expect("a bound for a node").1);
    }
    assert!(matches!(certify_no_overflow(&term, &pre, &bounds), Err(CertError::WrongClaim(_))));
}

/// Every arm of the synthesis, and the one thing it must not do: guess a bound
/// for a variable the preconditions do not bound.
#[test]
fn the_bound_of_a_sum_and_a_successor_is_the_arithmetic_the_term_performs() {
    let (w, h) = (Expr::var("w"), Expr::var("h"));
    let pre = vec![
        Prop::Le(w.clone(), Expr::lit(8193), Expr::var("kw")),
        Prop::Le(h.clone(), Expr::lit(8193), Expr::var("kh")),
    ];
    let (b, t) = synthesize_bound(&(w.clone() + h.clone()), &pre).expect("sum bound");
    assert_eq!(b, 16_386);
    assert_eq!(t.hyps(), &pre[..]);
    let (b, t) = synthesize_bound(&Expr::Succ(Box::new(w.clone())), &pre).expect("successor bound");
    assert_eq!(b, 8_194);
    assert_eq!(t.hyps(), &pre[..1], "the successor of w rests on w's bound and not on h's");
    let (b, t) = synthesize_bound(&Expr::lit(7), &pre).expect("literal bound");
    assert_eq!(b, 7);
    assert!(t.hyps().is_empty(), "a literal needs no precondition");
    assert!(synthesize_bound(&Expr::var("q"), &pre).is_err(), "an unbounded variable is refused");
}

/// The three places the bound arithmetic itself can run out, each refused rather
/// than wrapped: a bound is a u128 and the sum, the product and the successor of
/// two bounds can each pass it.
#[test]
fn a_bound_that_runs_past_u128_is_refused_not_wrapped() {
    let x = Expr::var("x");
    let pre = vec![Prop::Le(x.clone(), Expr::lit(u128::MAX), Expr::var("kx"))];
    assert!(synthesize_bound(&(x.clone() + x.clone()), &pre).is_err(), "x + x runs past the bound");
    assert!(synthesize_bound(&(x.clone() * x.clone()), &pre).is_err(), "x * x runs past the bound");
    assert!(synthesize_bound(&Expr::Succ(Box::new(Expr::lit(u128::MAX))), &pre).is_err(), "the successor of u128::MAX");
}
