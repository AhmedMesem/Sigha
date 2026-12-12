//! The root package's integration tests, one module each.
//!
//! Each file here was its own test binary until 12 December: `cargo test` links
//! one binary per file, and 194 binaries in a suite run spent 40.6 s of the
//! suite's compile time on link steps alone. The module path is the file name,
//! so a test that was `foo` in the binary `pdf_type3` is now `pdf_type3::foo` in
//! this one - the check in `.github/scripts/test-binary-merge-check.py` is what says
//! every one of them is still here under that name.
//!
//! Eight files stay their own binaries on purpose: they set environment
//! variables, change the working directory, or hold process-global state, and
//! `cargo test` runs one binary's tests on threads of one process. nextest runs
//! one process per test and would make them safe; the Windows job is `cargo
//! test`, so they stay out until that changes.
mod common;

mod audio_progress;
mod bmp_bit_fields;
mod bmp_core_header;
mod cell_paragraphs_writers;
mod colour_corpus_without_the_external_tool;
mod data_table_provenance;
mod doctor_pdf_font_verdict;
mod docx_cell_paragraphs_md;
mod docx_comment_said_once;
mod docx_header_footer;
mod fixtures_are_what_was_committed;
mod foreign_files;
mod gltf_zero_accessor_budget;
mod gsub_type5;
mod icc_profile_budget;
mod image_writer_roundtrip;
mod jbig2_page_information_budget;
mod jbig2_tiny_page;
mod jbig2_unknown_height_grow;
mod jpeg_four_one_one;
mod jpeg_frame_refusals;
mod md_hash_line_does_not_hang;
mod no_real_phone_number;
mod no_third_party_code;
mod odt_header_footer;
mod one_package_holds_the_sigha_binary;
mod pdf_arabic_text_reads_back;
mod pdf_canvas_budget;
mod pdf_declared_area_budget;
mod pdf_declared_no_character;
mod pdf_face_is_stated;
mod pdf_fixture_pages;
mod pdf_flate_stream_budget;
mod pdf_nesting_past_the_cap_names_the_reader;
mod pdf_page_raster_budget;
mod pdf_picture_refusals;
mod pdf_raster_picture_budget;
mod pdf_shaped_face;
mod pdf_simple_font_without_encoding;
mod pdf_text_loss_is_counted;
mod pdf_thin_page_is_named_not_fatal;
mod pdf_type3;
mod pdf_wide_cidrange_does_not_exhaust_memory;
mod png_declared_size_budget;
mod repair;
mod script_text_not_dropped;
mod sniff_extensionless;
mod tiff_corpus_pin;
mod tiff_declared_size_budget;
mod tiff_fax;
mod tiff_fill_order;
mod tiff_samples_row_budget;
mod tiff_orientation;
mod tiff_planar;
mod tiff_samples_per_pixel_zero;
mod tiff_tiled;
mod tiff_white_point;
mod video_frame_choice;
mod video_gif_frame_budget;
mod vk_free_list;
mod vp8l_declared_size_budget;
mod xlsx_table_losses;
mod xml_refusal;
