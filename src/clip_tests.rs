//! What the window answers when another program asks it for the clipboard.
//!
//! The reply is built by one function so it can be checked without a server, and
//! the cases live here rather than in `x11.rs` because the sentence walk reads
//! every literal in the window sources: a right-to-left line in a test is text
//! no window shows, and it belongs beside the other test modules.

use crate::wui::x11::{notify_property, selection_reply};

#[test]
fn a_request_for_the_types_offers_the_text_and_nothing_else() {
    let (ty, data) = selection_reply(100, 101, 102, 100, "hi");
    assert_eq!(ty, 102);
    assert_eq!(data.len(), 8);
    assert_eq!(u32::from_le_bytes([data[0], data[1], data[2], data[3]]), 100);
    assert_eq!(u32::from_le_bytes([data[4], data[5], data[6], data[7]]), 101);
}

#[test]
fn a_request_for_the_text_gets_the_text_in_the_order_it_was_written() {
    let (ty, data) = selection_reply(100, 101, 102, 101, "\u{633}\u{644}\u{627}\u{645} \u{639}\u{644}\u{64a}\u{643}\u{645}");
    assert_eq!(ty, 101);
    let got = String::from_utf8(data).expect("utf-8");
    assert_eq!(got.chars().count(), 10);
    assert_eq!(got.chars().next(), Some('\u{633}'));
    assert_eq!(got.chars().last(), Some('\u{645}'));
}

#[test]
fn a_request_for_a_type_this_does_not_serve_is_answered_with_nothing() {
    let (ty, data) = selection_reply(100, 101, 102, 999, "hi");
    assert_eq!(ty, 0);
    assert!(data.is_empty());
}

#[test]
fn a_notify_names_the_property_the_answer_was_written_to() {
    assert_eq!(notify_property(true, 249), 249);
}

#[test]
fn a_notify_names_no_property_when_the_write_failed() {
    assert_eq!(notify_property(false, 249), 0);
}
