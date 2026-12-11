//! This crate's integration tests as one binary.
//!
//! Each file under `tests/` used to be its own test binary, and every binary
//! linked the whole crate: 114 of them across the workspace, and on 11 December
//! that linking was 35-47 s of every suite shard's step. The files that can share
//! a process are modules of this binary now.
//!
//! Nothing moved and nothing was deleted: `
#[path = "audio_progress.rs"]
mod audio_progress;

#[path = "bmp_bit_fields.rs"]
mod bmp_bit_fields;

#[path = "bmp_core_header.rs"]
mod bmp_core_header;

#[path = "cell_paragraphs_writers.rs"]
mod cell_paragraphs_writers;

#[path = "colour_corpus_without_the_external_tool.rs"]
mod colour_corpus_without_the_external_tool;

#[path = "data_table_provenance.rs"]
mod data_table_provenance;

#[path = "docx_cell_paragraphs_md.rs"]
mod docx_cell_paragraphs_md;

#[path = "docx_comment_said_once.rs"]
mod docx_comment_said_once;

#[path = "docx_header_footer.rs"]
mod docx_header_footer;

#[path = "fixtures_are_what_was_committed.rs"]
mod fixtures_are_what_was_committed;

#[path = "foreign_files.rs"]
mod foreign_files;

#[path = "gsub_type5.rs"]
mod gsub_type5;

#[path = "image_writer_roundtrip.rs"]
mod image_writer_roundtrip;

#[path = "jpeg_four_one_one.rs"]
mod jpeg_four_one_one;

#[path = "jpeg_frame_refusals.rs"]
mod jpeg_frame_refusals;

#[path = "md_hash_line_does_not_hang.rs"]
mod md_hash_line_does_not_hang;

#[path = "no_real_phone_number.rs"]
mod no_real_phone_number;

#[path = "no_third_party_code.rs"]
mod no_third_party_code;

#[path = "odt_header_footer.rs"]
mod odt_header_footer;

#[path = "one_package_holds_the_sigha_binary.rs"]
mod one_package_holds_the_sigha_binary;

#[path = "pdf_array_item_budget.rs"]
mod pdf_array_item_budget;

#[path = "pdf_declared_no_character.rs"]
mod pdf_declared_no_character;

#[path = "pdf_face_is_stated.rs"]
mod pdf_face_is_stated;

#[path = "pdf_fixture_pages.rs"]
mod pdf_fixture_pages;

#[path = "pdf_nesting_past_the_cap_names_the_reader.rs"]
mod pdf_nesting_past_the_cap_names_the_reader;

#[path = "pdf_picture_refusals.rs"]
mod pdf_picture_refusals;

#[path = "pdf_simple_font_without_encoding.rs"]
mod pdf_simple_font_without_encoding;

#[path = "pdf_text_loss_is_counted.rs"]
mod pdf_text_loss_is_counted;

#[path = "pdf_thin_page_is_named_not_fatal.rs"]
mod pdf_thin_page_is_named_not_fatal;

#[path = "pdf_type3.rs"]
mod pdf_type3;

#[path = "pdf_wide_cidrange_does_not_exhaust_memory.rs"]
mod pdf_wide_cidrange_does_not_exhaust_memory;

#[path = "pdf_shaped_face.rs"]
mod pdf_shaped_face;

#[path = "repair.rs"]
mod repair;

#[path = "script_text_not_dropped.rs"]
mod script_text_not_dropped;

#[path = "sniff_extensionless.rs"]
mod sniff_extensionless;

#[path = "tiff_corpus_pin.rs"]
mod tiff_corpus_pin;

#[path = "tiff_fax.rs"]
mod tiff_fax;

#[path = "tiff_fill_order.rs"]
mod tiff_fill_order;

#[path = "tiff_orientation.rs"]
mod tiff_orientation;

#[path = "tiff_planar.rs"]
mod tiff_planar;

#[path = "tiff_samples_per_pixel_zero.rs"]
mod tiff_samples_per_pixel_zero;

#[path = "tiff_tiled.rs"]
mod tiff_tiled;

#[path = "tiff_white_point.rs"]
mod tiff_white_point;

#[path = "video_frame_choice.rs"]
mod video_frame_choice;

#[path = "vk_free_list.rs"]
mod vk_free_list;

#[path = "xlsx_table_losses.rs"]
mod xlsx_table_losses;

/// Every top-level `.rs` file in `tests/` runs in some binary.
///
/// `autotests = false` means a file that is neither a module of this binary nor
/// declared in `Cargo.toml` compiles to nothing, and a suite that silently skips
/// a file is green about tests that do not exist. `tests/pdf_shaped_face.rs` sat
/// in that hole until this check existed. Subdirectories are not test targets and
/// are not walked.
#[test]
fn every_test_file_in_this_crate_runs_in_a_binary() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
    let me = include_str!("suite.rs");
    let manifest = include_str!("../Cargo.toml");
    let mut saw_a_module = false;
    for entry in std::fs::read_dir(dir).expect("the tests directory is beside this file") {
        let entry = entry.expect("a readable entry");
        if entry.path().is_dir() {
            continue;
        }
        let name = entry.file_name().into_string().expect("utf-8");
        if !name.ends_with(".rs") || name == "suite.rs" {
            continue;
        }
        if name == "pdf_type3.rs" {
            saw_a_module = true;
        }
        let stem = name.trim_end_matches(".rs");
        let as_module = me.contains(&format!("mod {};", stem)) && me.contains(&format!("path = \"{}\"", name));
        let as_own_binary = manifest.contains(&format!("path = \"tests/{}\"", name));
        assert!(
            as_module || as_own_binary,
            "tests/{} runs in no binary: `autotests = false` makes a file that is not a module \
             of tests/suite.rs and has no `[[test]]` entry compile to nothing, so its tests never \
             run and nothing says so",
            name
        );
    }
    assert!(
        saw_a_module,
        "the directory walk did not see tests/pdf_type3.rs: it is not reading this crate's tests/"
    );
}
