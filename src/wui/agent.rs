//! The Chat tab: the client half of the agent interface.
//!
//! `sigha_ipc` is the server end of every tool call. This module is the other
//! end: it starts one agent process, owns its stdin and stdout, draws what comes
//! back, and is the only place a staged change can be accepted.
//!
//! # Where it sits
//!
//! A tab, not a dock, and not a floating card. The tab row already carries a tab
//! that is not a file: `START_TAB` in `demo` is a sentinel whose first character
//! is NUL, so it can never collide with a path, and every place that treats a
//! tab as a document filters it out. The Chat is the same shape:
//!
//! ```text
//! pub const CHAT_TAB: &str = "\u{0}chat";
//! ```
//!
//! and one arm in each of the six places that special-case the sentinel: the
//! document count, the shown-document lookup, the session writer, the tab row's
//! own drawing, the body dispatch, and `pane()`. Nothing else. It inherits the
//! tab row, the split (`pane_b`, `split_ratio`, the draggable divider), the close
//! path and the scroll column of a tab body, for about two hundred lines instead
//! of a new layout that reuses none of it. The terminal tab is the same shape
//! under its own sentinel, so the two are siblings in one row.
//!
//! Because `pane_b` takes any tab id, the Chat can sit beside a document in the
//! split, which is the arrangement the review card wants: the document on the
//! left, the change on the right.
//!
//! A sentinel tab is not written to the session file. Reopening the window should
//! not reopen a conversation about the person's files without them asking; the
//! transcript on disk is what survives.
//!
//! # What it draws
//!
//! A scroll column of turns. A turn is a text block, and under it one row per
//! tool call. A call row is the state, the tool name, one line of arguments, and
//! a button: show a file, or review a staged change.
//!
//! A call has three settled states, matching the protocol's answers. In flight,
//! with the stage the converter reports. Answered, as done, refused or failed,
//! with the pieces listed under it when the result is not complete, worded the
//! way the rest of the window words them. Staged, where the row becomes a review
//! card.
//!
//! Refused and failed calls are rows, not red text inside the agent's prose. The
//! agent's own words are not evidence of what the app did; the row is.
//!
//! # The review card
//!
//! One card per file, holding that file's staged changes, drawn in the tab
//! rather than as a modal, because the person needs to see the file while they
//! judge the change.
//!
//! The loss ledger comes first, in sentences, because it is the part a person
//! cannot see by looking at the text. A loss whose fidelity is dropped or
//! refused is a line the person ticks before Accept is enabled, which is the
//! writer's own acknowledgement: the formats lane refuses the save without it.
//!
//! Then each change as two lines, the old text above with the changed span
//! marked and the new text below. For a cell, the same shape with the sheet and
//! the address. For a change that cannot be shown as text, the card names the
//! part that was rebuilt and why.
//!
//! Accept, Discard, and after an accept, Put it back, which restores the bytes
//! the accept replaced from memory. Accept is the only writer of an existing
//! file in this window, and it is not reachable from the protocol.
//!
//! # The ask card
//!
//! A read outside the session's own files uses the same card with no diff: the
//! path, why it is being asked for, and allow once, allow this folder, no. A
//! write never asks this way; a write stages, and the stage is the ask.
//!
//! # What it says when it cannot
//!
//! If the agent speaks no chat method, the tab shows the trace it can prove and
//! one line pointing at the terminal, rather than an empty box. If the agent
//! dies, it shows the exit status and the last call, and keeps every stage, so a
//! crash cannot lose a review the person was looking at.
//!
//! The transcript is written as it goes, one line per protocol message, under
//! the same state directory rules the trace log uses. A person can read what
//! happened without the app, and so can we when something goes wrong.
//!
//! # Widget ids
//!
//! Hits are keyed on explicit ids and the existing constants sit in blocks. The
//! Chat takes a block of its own, recorded beside them, and a test asserts no id
//! appears twice: a duplicate id is a click that lands on the wrong thing and
//! nothing else reports it.
