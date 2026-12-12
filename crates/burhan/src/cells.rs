//! The claims matrix's declarations: `cell!`, and the types it builds.
//!
//! [`cell!`] writes one cell of a claims matrix: the row (the operation), the
//! column (the property), the state, the evidence, the risk, the shape and the
//! note. The declaration expands to a typed `const` item, so a word that is not
//! one of the values below is a compile error on the line that wrote it, and no
//! string reaches whatever reads the table. The framework is بيّنة (bayyina), and
//! in this tree it is this module.
//!
//! Why a declaration and not a data file: the matrix was
//! `gates/matrix/burhan.tsv`, 66 cells in one file, and every theorem pull
//! request edited it. Measured on 12 December, every merge conflict across the 34
//! open pull requests was in a shared data file - that tsv, `gates/laws/*.txt`,
//! `docs/lanes.md` - and none was in code. A declaration that sits beside the
//! theorem is a line the branch that proves it already touches, so two branches
//! that prove different things stop meeting in one file.
//!
//! Why a source scan and not a linker section: collecting the declarations at run
//! time would take `inventory` or `linkme`, and this tree does not take
//! third-party code. The reader is `cargo xtask matrix`, which reads these
//! invocations out of the source and refuses a malformed one, a cell declared
//! twice, and a declaration the generated page does not carry.
//!
//! The words below are the whole vocabulary, and they are written twice: once
//! here, where a declaration that uses one the type does not have fails to
//! compile, and once in `crates/xtask/src/matrix.rs`, where a declaration that
//! uses one the page cannot print is refused. Two lists that disagree cannot be
//! silent, because both read the same 66 declarations on every run: a word added
//! here and not there is refused by the check, and a word removed here and left
//! there does not compile.

/// The four states a cell can be in.
///
/// `proved` - a theorem with that name is in the tree, at the file named.
/// `refuted` - the property is false, and a test asserts the counterexample.
/// `unwritten` - nobody wrote it: no theorem, no test, no counterexample.
/// `undefined` - the property is not a property of that row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Proved,
    Refuted,
    Unwritten,
    Undefined,
}

/// The operation a claim is about: the rows of the matrix.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    Add,
    Mul,
    Le,
    DivMod,
    Pow,
    Z,
}

/// The property a claim is about: the columns of the matrix.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Column {
    Commutative,
    Associative,
    DistributiveLeft,
    DistributiveRight,
    Identity,
    Cancellation,
    Monotone,
    Total,
    Distinct,
    Injective,
    Transport,
}

/// What rests on a cell that is not proved: 1 is a number in the program, 2 is
/// another proof, 3 is nothing yet. `None` on every cell that is not `unwritten`,
/// because a risk on a proved cell would be a number nobody reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Risk {
    One,
    Two,
    Three,
    None,
}

/// The category error an `undefined` cell is: a law that needs an order the row
/// has none of, a law that needs an operation where the row is a relation, or a
/// law that needs a second operation. `None` on every cell that is not
/// `undefined`, because a cell that is not a category error has no shape.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Order,
    Operation,
    SecondOperation,
    None,
}

/// One piece of evidence: a theorem at a file, a line and a fingerprint of its
/// own text, or a test by its path and its name. A cell with no evidence carries
/// an empty slice.
///
/// The fingerprint is what keeps a cell's word about a theorem honest. A name and
/// a line say a function is there; they say nothing about whether it still proves
/// what the cell claims, so a proof that was edited into proving something else
/// left the cell reading `proved`. The digest is computed from the function's own
/// text by `cargo xtask matrix --print-digests`, and `matrix --check` recomputes
/// it from the tree on every run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Evidence {
    Theorem { name: &'static str, file: &'static str, line: u32, digest: &'static str },
    Test { path: &'static str },
}

/// One cell, as [`cell!`] writes it.
pub struct Cell {
    pub row: Row,
    pub column: Column,
    pub state: State,
    pub evidence: &'static [Evidence],
    pub risk: Risk,
    pub shape: Shape,
    pub note: &'static str,
}

/// `a == b` in a `const fn`. `str` equality is not const, so this is the byte
/// comparison it would call.
const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// The state a declaration names. A word outside the four fails the constant and
/// stops the build on the line that wrote it.
pub const fn state(name: &'static str) -> State {
    if same(name, "proved") {
        State::Proved
    } else if same(name, "refuted") {
        State::Refuted
    } else if same(name, "unwritten") {
        State::Unwritten
    } else if same(name, "undefined") {
        State::Undefined
    } else {
        panic!("a cell's state is one of proved, refuted, unwritten, undefined")
    }
}

/// The row a declaration names.
pub const fn row(name: &'static str) -> Row {
    if same(name, "add") {
        Row::Add
    } else if same(name, "mul") {
        Row::Mul
    } else if same(name, "le") {
        Row::Le
    } else if same(name, "divmod") {
        Row::DivMod
    } else if same(name, "pow") {
        Row::Pow
    } else if same(name, "z") {
        Row::Z
    } else {
        panic!("a cell's row is one of add, mul, le, divmod, pow, z")
    }
}

/// The column a declaration names.
pub const fn column(name: &'static str) -> Column {
    if same(name, "commutative") {
        Column::Commutative
    } else if same(name, "associative") {
        Column::Associative
    } else if same(name, "distributive-left") {
        Column::DistributiveLeft
    } else if same(name, "distributive-right") {
        Column::DistributiveRight
    } else if same(name, "identity") {
        Column::Identity
    } else if same(name, "cancellation") {
        Column::Cancellation
    } else if same(name, "monotone") {
        Column::Monotone
    } else if same(name, "total") {
        Column::Total
    } else if same(name, "distinct") {
        Column::Distinct
    } else if same(name, "injective") {
        Column::Injective
    } else if same(name, "transport") {
        Column::Transport
    } else {
        panic!("a cell's column is one of the eleven in `Column`")
    }
}

/// The risk a declaration names.
pub const fn risk(name: &'static str) -> Risk {
    if same(name, "1") {
        Risk::One
    } else if same(name, "2") {
        Risk::Two
    } else if same(name, "3") {
        Risk::Three
    } else if same(name, "-") {
        Risk::None
    } else {
        panic!("a cell's risk is 1, 2, 3, or - for a cell that is not unwritten")
    }
}

/// The shape a declaration names.
pub const fn shape(name: &'static str) -> Shape {
    if same(name, "order") {
        Shape::Order
    } else if same(name, "operation") {
        Shape::Operation
    } else if same(name, "second-operation") {
        Shape::SecondOperation
    } else if same(name, "-") {
        Shape::None
    } else {
        panic!("an undefined cell's shape is order, operation or second-operation, and every other cell says -")
    }
}

/// A theorem at a file, a line and a fingerprint of the function's text, for a
/// cell's evidence list.
pub const fn theorem(
    name: &'static str,
    file: &'static str,
    line: u32,
    digest: &'static str,
) -> Evidence {
    Evidence::Theorem { name, file, line, digest }
}

/// A test by its path and its name, for a cell's evidence list.
pub const fn test(path: &'static str) -> Evidence {
    Evidence::Test { path }
}

/// One cell of a claims matrix, at the definition site of what it is about.
///
/// Every field is a string literal in the matrix's own words, and the macro turns
/// each one into the enum it belongs to, so the declaration reads like the row it
/// replaces and the item it builds holds no string. A field that is missing, a
/// word that is not in the vocabulary, and a value that is not a literal are all
/// compile errors on this line.
///
/// ```ignore
/// cell! {
///     row: "add",
///     column: "commutative",
///     state: "proved",
///     evidence: [theorem("add_comm", "peano.rs", 250, "2160a00d099c0415")],
///     risk: "-",
///     shape: "-",
///     note: "-",
/// }
/// ```
macro_rules! cell {
    (
        row: $row:literal,
        column: $column:literal,
        state: $state:literal,
        evidence: [$($piece:expr),* $(,)?],
        risk: $risk:literal,
        shape: $shape:literal,
        note: $note:literal $(,)?
    ) => {
        const _: $crate::cells::Cell = $crate::cells::Cell {
            row: $crate::cells::row($row),
            column: $crate::cells::column($column),
            state: $crate::cells::state($state),
            evidence: &[$($piece),*],
            risk: $crate::cells::risk($risk),
            shape: $crate::cells::shape($shape),
            note: $note,
        };
    };
}

pub(crate) use cell;
