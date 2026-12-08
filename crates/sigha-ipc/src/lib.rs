#![forbid(unsafe_code)]

//! The interface between Sigha and an agent.
//!
//! Base: 56b00d9 (tree 68ba3c78). The framing and the envelope are here; every
//! tool below is still the shape it will be built to, and the design stays in
//! this header because a shape written next to the bodies it describes is the
//! only kind that does not drift from them.
//!
//! # What is here now
//!
//! `framing` is the pipe: one message per line, a limit of one mebibyte per line
//! that refuses rather than guesses, and a fault that says whether the
//! connection can carry on after it. `dispatch` is the envelope: it checks a
//! request, answers a notification with nothing, refuses a response that arrives
//! where a request was expected, and speaks `initialize`, `ping`, `tools/list`
//! and `tools/call`. `tool` is the shape of a tool, so the table in the
//! application is data and adding a tool is one line there. `json` is the writer
//! the tree did not have; the reader is the tree's own, reachable now as
//! `sigha_base::json`.
//!
//! `gate` is the only door a path comes through, and it is the part of the
//! design above that is built rather than described: `Wanted` is the string an
//! agent sent and has no accessor that yields a path, `Allowed` is what the gate
//! admits, and a tool body takes `Allowed`. A session's roots are fixed at
//! startup (`sigha --mcp --root DIR`), no root admits nothing, and every refusal
//! is written as one line naming the path and the root it was compared against.
//! `stage` is ring C: a change to a file that already exists goes on a shelf and
//! waits for the person's accept, and `Policy` is the one function that decides
//! between writing it, staging it, and refusing it with `no_reviewer` because
//! nobody is there to accept it. `wire` is the one writer the serving thread and
//! the progress ticker share, so an answer and a progress note cannot tear each
//! other's line. `dispatch` runs the pipe on two threads: one reads, so a cancel
//! can be recorded while a call is still running, and one serves.
//!
//! The binary is `sigha --mcp` in `crates/sigha-cli`, and the table it serves is
//! `src/mcp.rs` in the application. Two tools so far: `convert`, and `review`,
//! which lists, shows and discards what is on the shelf. Accept is not a tool.
//!
//! The tests take one connection through one request to one response, take a
//! line one byte over the limit to a refusal that names the limit and ends the
//! connection, drive the real binary over a real pipe, and take the gate through
//! `..`, a symlink that lands outside, a root that is a prefix of another name,
//! a name that can walk, and a root that does not exist.
//!
//! # What this is
//!
//! Two programs, one protocol.
//!
//! `sigha --mcp [--root DIR]...` runs the tool server alone on stdio, with no
//! window. Any client that speaks the protocol can drive the app through it,
//! which is the whole of the "any agent" promise, and it is testable against a
//! client we did not write.
//!
//! The window runs the same server in process and adds the client half, the
//! Chat tab (src/wui/agent.rs). The tab starts one agent process, owns its
//! stdin and stdout, and is the server end of every tool call. Because it owns
//! the pipe it can draw every call and every result without asking the agent to
//! report on itself.
//!
//! One pipe carries both directions. The agent calls the app's tools and the
//! tab calls the agent's chat method, which is the ordinary bidirectional case
//! for this protocol. Ids are strings prefixed by the side that minted them
//! (`ui-7` from the tab, `ag-3` from the agent), so a response can never be
//! read as a request. The reader routes by shape: `method` present means a
//! request to answer, `result` or `error` present means a response to match.
//!
//! Framing is one JSON object per line, UTF-8, newline terminated, one mebibyte
//! per line, longer refused. No length headers: both ends are ours, and a line
//! reader is `fill_buf` on a `BufRead`. The JSON reader is the tree's own, at
//! `crates/sigha-base/src/mesh/json.rs`, reachable now as `sigha_base::json`.
//! The writer it never had is `crate::json`: not the build-time one in `xtask`,
//! which cannot be linked here, and not a second JSON in the tree.
//!
//! `dispatch::LATEST` is the newest revision this build speaks, and
//! `dispatch::SUPPORTED` is the list it belongs to. A client that names one of
//! those is answered with the same one; a client that names anything else is
//! answered with `LATEST` and decides whether it can go on, which is what the
//! specification asks for. The revision of 2026-07-28 begins a different era
//! (no `initialize`, a `server/discover` advertisement instead), and this build
//! does not speak it yet; `dispatch` says so where the constant is.
//!
//! # The decision: staged, and the person's accept is the only commit
//!
//! A change to a file that already exists is staged, and applied only when the
//! person accepts it in the Chat tab. Anything written to a new path is applied
//! directly.
//!
//! The app can prove a file's integrity. It cannot prove an agent's intent.
//! Every write path already rebuilds the whole output and checks it before
//! anything touches disk: `docx_edit::check_before_writing` re-opens the
//! candidate archive and compares every part the edit does not touch byte for
//! byte, and `util::write_atomic` writes a temp file, syncs it, and
//! renames it over the target with the original's permissions. So the file that
//! lands is always exactly the file the app built. None of that says it is the
//! file the person meant. A perfectly intact document with paragraph 3
//! rewritten instead of paragraph 4 passes every one of those checks, and that
//! is the failure that would make this feature untrustworthy on its first day.
//!
//! Staging costs almost nothing here, because the write is already two-phase.
//! `FormatAdapter::write_edit` returns the finished bytes, the parts it rewrote
//! and a note, without touching the disk, and `FormatAdapter::losses` computes
//! the loss ledger from the in-memory document. A stage is that value held in
//! memory; accept is `util::write_atomic` on those bytes. There is no second write
//! path to build and no second set of bugs to keep in step.
//!
//! The person's file is the only thing in this app that cannot be regenerated.
//! Conversions never overwrite: every target goes through `Names::resolve`,
//! which goes through `free_path_with`, which refuses a path that exists and
//! numbers the new one. An edit has no such net. It lands on the original.
//!
//! What direct application would have bought is speed on long jobs, and staging
//! keeps most of it by making the unit of review a change set rather than a
//! call: the Chat tab groups the changes to one file into one card with one
//! Accept, so a forty-paragraph rewrite is one click, not forty.
//!
//! A stage is a promise about bytes that were true when the tool ran, not a
//! lock. Accept re-runs `check_before_writing` against the file as it is at that
//! moment and refuses with `stale_read` when the file moved underneath it. The
//! tree already does this at paragraph granularity: `must_contain` in
//! `docx_edit::set_paragraph_text` refuses when the paragraph no longer holds
//! the text the caller expected. This is the same idea, one level up.
//!
//! Accept keeps the bytes it replaced, in memory, for the life of the session,
//! so "put it back" is one click and needs no disk copy. That is what makes
//! accepting cheap to be wrong about, and it is the other half of the decision.
//!
//! # The gate
//!
//! Four rings. The fourth is what makes "modify anything" survivable.
//!
//! A. Read without asking: the files the person already opened in this window.
//!    Every path in the session list and every open tab, every entry in the
//!    folder the picker is showing, the app's own facts (build, matrix, doctor),
//!    and the changes this session staged. That is already the app's whole
//!    working set: a file entry is only ever built from a drop, a picker or a
//!    recents row, so nothing in the app reads a file the person did not point
//!    at, and the agent inherits exactly that.
//!
//! B. Ask once per session: any path outside A. One card, the path, Allow once,
//!    Allow this folder, No. The grant lives in the gate and dies with the
//!    session. It is not written to the session file, because a permission that
//!    outlives the window is one the person will not remember giving.
//!
//! C. Ask every time, by staging: any write to a file that already exists. The
//!    ask is not a dialog per call, it is the review card, and its Accept is
//!    the click.
//!
//! D. Never, in the first version: write any path outside A (if it cannot be
//!    staged in front of the person it cannot be written, so a read grant can
//!    never become a write grant); overwrite through `sigha_convert` (the
//!    target must not exist, and the gate checks rather than trusting the
//!    call); delete, rename or move a file; write the app's own state (the
//!    session file, the settings file, the trace log); change its own
//!    permission; run a program it names (the only external programs are the
//!    OCR engine and the video fallback, called with the app's own argument
//!    lists, and no tool takes a command line); fetch a URL (`sigha-net` is in
//!    the tree and no tool exposes it, and a document's external links are
//!    never fetched); run a macro (a macro part is kept as it was).
//!
//! Where the decision is enforced, so a second tool cannot be the way around
//! the first:
//!
//! 1. One gate, before any tool body runs. A request is parsed into a typed
//!    `Call` whose path fields are `Wanted`, an unresolved string with no
//!    accessor that yields a `PathBuf`. The gate is the only thing that turns a
//!    `Wanted` into an `Allowed(PathBuf)`, and only after ring A, B or C says
//!    yes. A tool body receives `Allowed`, so there is no path constructor
//!    outside the gate for a second tool to use.
//! 2. The commit is not on the protocol surface. `sigha_review` lists, shows and
//!    discards. Accept is a button in the Chat tab and the only caller of
//!    `util::write_atomic` for an existing file. An agent cannot accept its own
//!    stage, because accept is not a method it can call.
//! 3. The loss check lives inside the writer. A stage whose ledger blocks the
//!    save, or has losses nobody acknowledged, cannot be written until each
//!    dropped feature is named and acknowledged. That check already exists in
//!    the formats lane: `Ledger::blocks_save`, `Ledger::unacknowledged`,
//!    `WriteOptions { acknowledged }` and the refusal key
//!    `edit_refusal_unacknowledged_loss`. This crate inherits it and must not
//!    restate it. A reviewer looking for the gate here will not find it, and
//!    that is correct: it is in the writer, where a second tool cannot skip it.
//! 4. Path shape is checked the way the tree already checks archive paths.
//!    `formats::opc::clean` and `resolve` refuse `..` escapes inside a package;
//!    the gate does the same for the filesystem: canonicalize, require the
//!    result under an allowed root, and refuse a symlink that lands outside.
//!
//! Headless: `sigha --mcp` has nobody looking at a card, so writes to existing
//! files are refused with `no_reviewer`, and `--allow-direct-writes` is the one
//! documented flag that lifts it for a scripted pipeline whose operator has
//! decided that. The default is that nobody's file is overwritten by an agent
//! nobody watched.
//!
//! # What a call returns
//!
//! Four statuses, and a partial that names its piece.
//!
//! ```text
//! applied  on disk, or the read returned what was asked
//! staged   nothing on disk changed; a change waits under change_id
//! refused  understood, and will not; nothing was written
//! failed   tried, and could not; nothing was written
//! ```
//!
//! Refused and failed are separate because the app already separates them in
//! its own type. `RefusalKind` has `NotImplemented`, `ToolMissing`,
//! `Unreadable`, `LanguageDataMissing`, `NoTextFound`, `InputNotFound`,
//! `Unidentified` and `EmptyDocument` on one side, and `Failed`,
//! `ConverterStopped` and `WriteFailed` on the other. The first group is an
//! answer about what this build is; the second is an accident. An agent's next
//! move differs for each, so the protocol must not merge them.
//!
//! A refusal is a result, never a JSON-RPC error. An error is only ever a
//! malformed request: bad JSON, unknown method, wrong argument type, unknown
//! tool. Refusals that come back as errors are how a refusal gets mistaken for
//! a crash.
//!
//! ```text
//! {"status":"staged","complete":true,"changed":[],"pieces":[],
//!  "change_id":"c-1",
//!  "review":{"losses":[{"feature":"charts","fidelity":"dropped","count":2}]}}
//! ```
//!
//! `code` carries a stable machine key on refused and failed. The vocabulary
//! already exists in two places and both are already strings: `RefusalKind`, and
//! the edit keys the write paths embed in their messages
//! (`edit_refusal_text_mismatch`, `edit_refusal_unacknowledged_loss`,
//! `edit_refusal_cross_run`, `xlsx_formula`, `xlsx_date_cell`,
//! `xlsx_cell_attributes`, `xlsx_merged`, `edit_readonly_para_missing`). They
//! exist today for a person reading a log; the protocol makes them the contract.
//!
//! `note` is the app's own sentence, in whichever of the ten interface languages
//! the person chose. It is for the person. The agent must never parse it, and
//! the tool descriptions say so.
//!
//! `pieces` with `complete: false` is the partial, carried as the typed warnings
//! the readers already produce: a dropped picture with its page and why, a part
//! that was not a picture, a checksum that did not match, text guessed in a
//! count of how many of how many, a comment count. Each names its piece. A
//! partial that says "some images were dropped" is the failure this field
//! exists to prevent.
//!
//! `repaired` says when the app worked from a repaired copy, and which copy.
//!
//! `progress` is emitted as a progress notification from the same cell the
//! window reads, so the tab and the agent see the same stage.
//!
//! Cancellation cancels a job that has not started. A running conversion cannot
//! be stopped today, because the converter has no cancellation flag, so
//! cancelling one is refused with `cancel_too_late` and the tab offers "stop
//! after this file" instead of a button that lies.
//!
//! # The tools
//!
//! Eight, in four classes: read, new file, existing file, ui. The class is part
//! of the definition and the gate keys on it.
//!
//! Every tool that names a format reads its accepted targets from the matrix at
//! call time. `matrix::targets` is the one place the offer is decided and its
//! own tests hold it to the window's list, so a tool cannot promise a
//! conversion the build does not have: it asks `matrix::cell` and gets
//! `State::Absent` back. No tool here carries a format list of its own, and the
//! descriptions returned by `tools/list` are generated from the same definition
//! the dispatcher uses, so a tool cannot be described as doing more than its
//! body does.
//!
//! ```text
//! sigha_about    read           this build and this machine: matrix counts,
//!                               doctor verdicts
//! sigha_inspect  read           what a file is and what is inside it: content
//!                               identity, name disagreement, metadata, pages,
//!                               paragraphs, sheets
//! sigha_plan     read           for one input, every target with its cell state
//! sigha_read     read           text out of a file, or pages as images, with
//!                               the route each piece came from
//! sigha_convert  new file       one conversion to a new path; the OCR and media
//!                               routes are cells in the matrix, not new tools
//! sigha_edit     existing file  stage a paragraph, a run style, a cell
//! sigha_review   existing file  list, show, discard. Accept is not here
//! sigha_show     ui             put a file, or one page, in front of the person
//! ```
//!
//! Deliberately not tools: delete, rename, move, settings, session state,
//! arbitrary byte writes, a shell, a network fetch, running a macro. The app has
//! none of these verbs today either: the file row's remove drops a row from the
//! list and touches no file.
//!
//! `sigha_read` bounds what it returns: pages, a byte cap, and a truncation flag
//! with the call that continues. `sigha_edit` always takes the text the caller
//! expects to find and a digest of the whole file, so a stale read becomes a
//! refusal instead of a wrong write.
//!
//! # What this crate does not own
//!
//! The typed field beside the result line. `convert_once` flattens every route
//! into one sentence and the values it is built from are in hand at each arm and
//! then joined into prose; an interface needs them as fields, not as English.
//! That field is the UI lane's outcome series, in flight now. This crate reads
//! it. It must not define a second one.
//!
//! The loss ledger and its acknowledgement, which belong to the formats lane and
//! are already enforced there.
//!
//! # Out of scope in the first version
//!
//! A remote transport: stdio only, and `sigha-net` stays unexposed. A terminal
//! on Windows. Delete, rename, move, settings. Editing beyond what the tree can
//! edit today (docx paragraphs, runs and styles; xlsx cells), with the rest
//! refused by name. Multi-file transactions: a stage belongs to one file.
//! Image, PSD, 3D and video editing. Binary content over the pipe: the agent
//! gets paths and bounded text, and images go to the window. Sampling,
//! resources, prompts and model credentials; the app's own "AI" text enhancer
//! stays unwired. Permissions that outlive the session. An accept that cannot be
//! undone: the replaced bytes are kept for the session, and after the window
//! closes an accepted change is final.
//!
//! # The tests that keep this honest
//!
//! Every tool's accepted targets equal `matrix::targets` for its input, the way
//! the matrix's own tests hold the window to the list. A fake agent in the
//! harness drives the server over a pipe through one convert, one staged edit,
//! one refusal, one partial and one cancel. A gate test refuses `..` that
//! escapes a root and a symlink that lands outside one. A stage test refuses an
//! accept after the file changed on disk. A loss test refuses an accept that
//! drops a chart without the acknowledgement. They run in the existing gate.

// The framing and the envelope, and the writer the reader never had. The tools
// this header describes are built on these three, in that order.

pub mod dispatch;
pub mod framing;
pub mod gate;
pub mod json;
pub mod stage;
pub mod tool;
pub mod wire;
