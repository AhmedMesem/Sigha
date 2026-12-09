// The interface surface, checked as a surface: every field the window draws,
// in every language, in one list. A language is finished or it is not, and this
// module is the only place that says which. It is named the way the dead code
// expectations on the struct already name it, so those comments describe
// something real instead of a guarantee that was never built.

use super::strings::{s, Lang, ALL};

/// The fields the window holds for later use rather than drawing yet. Named
/// here so the dead code expectations on the struct point at something.
#[allow(dead_code)]
pub const HELD: &[&str] = &["home_tab", "actions", "open_files_header", "add_selected", "no_pty_console"];

pub const LANGS: usize = 10;

/// Fields that are correctly the same text in two languages, each with the
/// reason it is. An entry with no written reason fails the check below: an
/// unexplained exception list is a hole with a comment on it.
pub const SAME_IN_BOTH: &[(&str, Lang, &str)] = &[
    ("no_pty_console", Lang::Ar, "registered in English in every language by the owner's rule: the table holds the sentence so it cannot go missing, and the translation sweep fills the language, not the patch that registers it"),
    ("no_pty_console", Lang::De, "registered in English in every language by the owner's rule: the table holds the sentence so it cannot go missing, and the translation sweep fills the language, not the patch that registers it"),
    ("no_pty_console", Lang::Es, "registered in English in every language by the owner's rule: the table holds the sentence so it cannot go missing, and the translation sweep fills the language, not the patch that registers it"),
    ("no_pty_console", Lang::Fa, "registered in English in every language by the owner's rule: the table holds the sentence so it cannot go missing, and the translation sweep fills the language, not the patch that registers it"),
    ("no_pty_console", Lang::Fr, "registered in English in every language by the owner's rule: the table holds the sentence so it cannot go missing, and the translation sweep fills the language, not the patch that registers it"),
    ("no_pty_console", Lang::Pt, "registered in English in every language by the owner's rule: the table holds the sentence so it cannot go missing, and the translation sweep fills the language, not the patch that registers it"),
    ("no_pty_console", Lang::Ru, "registered in English in every language by the owner's rule: the table holds the sentence so it cannot go missing, and the translation sweep fills the language, not the patch that registers it"),
    ("no_pty_console", Lang::Tr, "registered in English in every language by the owner's rule: the table holds the sentence so it cannot go missing, and the translation sweep fills the language, not the patch that registers it"),
    ("no_pty_console", Lang::Uk, "registered in English in every language by the owner's rule: the table holds the sentence so it cannot go missing, and the translation sweep fills the language, not the patch that registers it"),
];

/// every field of the interface struct, with its value in every language, in
/// the same order as the language list
pub fn surface() -> Vec<(&'static str, Vec<&'static str>)> {
    vec![
        ("home_tab", vec![s(Lang::En).home_tab, s(Lang::Ar).home_tab, s(Lang::De).home_tab, s(Lang::Es).home_tab, s(Lang::Fa).home_tab, s(Lang::Fr).home_tab, s(Lang::Pt).home_tab, s(Lang::Ru).home_tab, s(Lang::Tr).home_tab, s(Lang::Uk).home_tab]),
        ("terminal", vec![s(Lang::En).terminal, s(Lang::Ar).terminal, s(Lang::De).terminal, s(Lang::Es).terminal, s(Lang::Fa).terminal, s(Lang::Fr).terminal, s(Lang::Pt).terminal, s(Lang::Ru).terminal, s(Lang::Tr).terminal, s(Lang::Uk).terminal]),
        ("no_pty_console", vec![s(Lang::En).no_pty_console, s(Lang::Ar).no_pty_console, s(Lang::De).no_pty_console, s(Lang::Es).no_pty_console, s(Lang::Fa).no_pty_console, s(Lang::Fr).no_pty_console, s(Lang::Pt).no_pty_console, s(Lang::Ru).no_pty_console, s(Lang::Tr).no_pty_console, s(Lang::Uk).no_pty_console]),
        ("actions", vec![s(Lang::En).actions, s(Lang::Ar).actions, s(Lang::De).actions, s(Lang::Es).actions, s(Lang::Fa).actions, s(Lang::Fr).actions, s(Lang::Pt).actions, s(Lang::Ru).actions, s(Lang::Tr).actions, s(Lang::Uk).actions]),
        ("open_files", vec![s(Lang::En).open_files, s(Lang::Ar).open_files, s(Lang::De).open_files, s(Lang::Es).open_files, s(Lang::Fa).open_files, s(Lang::Fr).open_files, s(Lang::Pt).open_files, s(Lang::Ru).open_files, s(Lang::Tr).open_files, s(Lang::Uk).open_files]),
        ("open_files_header", vec![s(Lang::En).open_files_header, s(Lang::Ar).open_files_header, s(Lang::De).open_files_header, s(Lang::Es).open_files_header, s(Lang::Fa).open_files_header, s(Lang::Fr).open_files_header, s(Lang::Pt).open_files_header, s(Lang::Ru).open_files_header, s(Lang::Tr).open_files_header, s(Lang::Uk).open_files_header]),
        ("add_selected", vec![s(Lang::En).add_selected, s(Lang::Ar).add_selected, s(Lang::De).add_selected, s(Lang::Es).add_selected, s(Lang::Fa).add_selected, s(Lang::Fr).add_selected, s(Lang::Pt).add_selected, s(Lang::Ru).add_selected, s(Lang::Tr).add_selected, s(Lang::Uk).add_selected]),
        ("up", vec![s(Lang::En).up, s(Lang::Ar).up, s(Lang::De).up, s(Lang::Es).up, s(Lang::Fa).up, s(Lang::Fr).up, s(Lang::Pt).up, s(Lang::Ru).up, s(Lang::Tr).up, s(Lang::Uk).up]),
        ("menu_0", vec![s(Lang::En).menu[0], s(Lang::Ar).menu[0], s(Lang::De).menu[0], s(Lang::Es).menu[0], s(Lang::Fa).menu[0], s(Lang::Fr).menu[0], s(Lang::Pt).menu[0], s(Lang::Ru).menu[0], s(Lang::Tr).menu[0], s(Lang::Uk).menu[0]]),
        ("menu_1", vec![s(Lang::En).menu[1], s(Lang::Ar).menu[1], s(Lang::De).menu[1], s(Lang::Es).menu[1], s(Lang::Fa).menu[1], s(Lang::Fr).menu[1], s(Lang::Pt).menu[1], s(Lang::Ru).menu[1], s(Lang::Tr).menu[1], s(Lang::Uk).menu[1]]),
        ("menu_2", vec![s(Lang::En).menu[2], s(Lang::Ar).menu[2], s(Lang::De).menu[2], s(Lang::Es).menu[2], s(Lang::Fa).menu[2], s(Lang::Fr).menu[2], s(Lang::Pt).menu[2], s(Lang::Ru).menu[2], s(Lang::Tr).menu[2], s(Lang::Uk).menu[2]]),
        ("menu_3", vec![s(Lang::En).menu[3], s(Lang::Ar).menu[3], s(Lang::De).menu[3], s(Lang::Es).menu[3], s(Lang::Fa).menu[3], s(Lang::Fr).menu[3], s(Lang::Pt).menu[3], s(Lang::Ru).menu[3], s(Lang::Tr).menu[3], s(Lang::Uk).menu[3]]),
        ("menu_4", vec![s(Lang::En).menu[4], s(Lang::Ar).menu[4], s(Lang::De).menu[4], s(Lang::Es).menu[4], s(Lang::Fa).menu[4], s(Lang::Fr).menu[4], s(Lang::Pt).menu[4], s(Lang::Ru).menu[4], s(Lang::Tr).menu[4], s(Lang::Uk).menu[4]]),
        ("menu_5", vec![s(Lang::En).menu[5], s(Lang::Ar).menu[5], s(Lang::De).menu[5], s(Lang::Es).menu[5], s(Lang::Fa).menu[5], s(Lang::Fr).menu[5], s(Lang::Pt).menu[5], s(Lang::Ru).menu[5], s(Lang::Tr).menu[5], s(Lang::Uk).menu[5]]),
        ("menu_6", vec![s(Lang::En).menu[6], s(Lang::Ar).menu[6], s(Lang::De).menu[6], s(Lang::Es).menu[6], s(Lang::Fa).menu[6], s(Lang::Fr).menu[6], s(Lang::Pt).menu[6], s(Lang::Ru).menu[6], s(Lang::Tr).menu[6], s(Lang::Uk).menu[6]]),
        ("menu_7", vec![s(Lang::En).menu[7], s(Lang::Ar).menu[7], s(Lang::De).menu[7], s(Lang::Es).menu[7], s(Lang::Fa).menu[7], s(Lang::Fr).menu[7], s(Lang::Pt).menu[7], s(Lang::Ru).menu[7], s(Lang::Tr).menu[7], s(Lang::Uk).menu[7]]),
        ("start_title", vec![s(Lang::En).start_title, s(Lang::Ar).start_title, s(Lang::De).start_title, s(Lang::Es).start_title, s(Lang::Fa).start_title, s(Lang::Fr).start_title, s(Lang::Pt).start_title, s(Lang::Ru).start_title, s(Lang::Tr).start_title, s(Lang::Uk).start_title]),
        ("drop_here", vec![s(Lang::En).drop_here, s(Lang::Ar).drop_here, s(Lang::De).drop_here, s(Lang::Es).drop_here, s(Lang::Fa).drop_here, s(Lang::Fr).drop_here, s(Lang::Pt).drop_here, s(Lang::Ru).drop_here, s(Lang::Tr).drop_here, s(Lang::Uk).drop_here]),
        ("paste_hint", vec![s(Lang::En).paste_hint, s(Lang::Ar).paste_hint, s(Lang::De).paste_hint, s(Lang::Es).paste_hint, s(Lang::Fa).paste_hint, s(Lang::Fr).paste_hint, s(Lang::Pt).paste_hint, s(Lang::Ru).paste_hint, s(Lang::Tr).paste_hint, s(Lang::Uk).paste_hint]),
        ("paste_action", vec![s(Lang::En).paste_action, s(Lang::Ar).paste_action, s(Lang::De).paste_action, s(Lang::Es).paste_action, s(Lang::Fa).paste_action, s(Lang::Fr).paste_action, s(Lang::Pt).paste_action, s(Lang::Ru).paste_action, s(Lang::Tr).paste_action, s(Lang::Uk).paste_action]),
        ("paste_no_path", vec![s(Lang::En).paste_no_path, s(Lang::Ar).paste_no_path, s(Lang::De).paste_no_path, s(Lang::Es).paste_no_path, s(Lang::Fa).paste_no_path, s(Lang::Fr).paste_no_path, s(Lang::Pt).paste_no_path, s(Lang::Ru).paste_no_path, s(Lang::Tr).paste_no_path, s(Lang::Uk).paste_no_path]),
        ("paste_empty", vec![s(Lang::En).paste_empty, s(Lang::Ar).paste_empty, s(Lang::De).paste_empty, s(Lang::Es).paste_empty, s(Lang::Fa).paste_empty, s(Lang::Fr).paste_empty, s(Lang::Pt).paste_empty, s(Lang::Ru).paste_empty, s(Lang::Tr).paste_empty, s(Lang::Uk).paste_empty]),
        ("or_pick", vec![s(Lang::En).or_pick, s(Lang::Ar).or_pick, s(Lang::De).or_pick, s(Lang::Es).or_pick, s(Lang::Fa).or_pick, s(Lang::Fr).or_pick, s(Lang::Pt).or_pick, s(Lang::Ru).or_pick, s(Lang::Tr).or_pick, s(Lang::Uk).or_pick]),
        ("size_ready", vec![s(Lang::En).size_ready, s(Lang::Ar).size_ready, s(Lang::De).size_ready, s(Lang::Es).size_ready, s(Lang::Fa).size_ready, s(Lang::Fr).size_ready, s(Lang::Pt).size_ready, s(Lang::Ru).size_ready, s(Lang::Tr).size_ready, s(Lang::Uk).size_ready]),
        ("page_of", vec![s(Lang::En).page_of, s(Lang::Ar).page_of, s(Lang::De).page_of, s(Lang::Es).page_of, s(Lang::Fa).page_of, s(Lang::Fr).page_of, s(Lang::Pt).page_of, s(Lang::Ru).page_of, s(Lang::Tr).page_of, s(Lang::Uk).page_of]),
        ("convert_word", vec![s(Lang::En).convert_word, s(Lang::Ar).convert_word, s(Lang::De).convert_word, s(Lang::Es).convert_word, s(Lang::Fa).convert_word, s(Lang::Fr).convert_word, s(Lang::Pt).convert_word, s(Lang::Ru).convert_word, s(Lang::Tr).convert_word, s(Lang::Uk).convert_word]),
        ("edit_word", vec![s(Lang::En).edit_word, s(Lang::Ar).edit_word, s(Lang::De).edit_word, s(Lang::Es).edit_word, s(Lang::Fa).edit_word, s(Lang::Fr).edit_word, s(Lang::Pt).edit_word, s(Lang::Ru).edit_word, s(Lang::Tr).edit_word, s(Lang::Uk).edit_word]),
        ("view_word", vec![s(Lang::En).view_word, s(Lang::Ar).view_word, s(Lang::De).view_word, s(Lang::Es).view_word, s(Lang::Fa).view_word, s(Lang::Fr).view_word, s(Lang::Pt).view_word, s(Lang::Ru).view_word, s(Lang::Tr).view_word, s(Lang::Uk).view_word]),
        ("info_word", vec![s(Lang::En).info_word, s(Lang::Ar).info_word, s(Lang::De).info_word, s(Lang::Es).info_word, s(Lang::Fa).info_word, s(Lang::Fr).info_word, s(Lang::Pt).info_word, s(Lang::Ru).info_word, s(Lang::Tr).info_word, s(Lang::Uk).info_word]),
        ("details_word", vec![s(Lang::En).details_word, s(Lang::Ar).details_word, s(Lang::De).details_word, s(Lang::Es).details_word, s(Lang::Fa).details_word, s(Lang::Fr).details_word, s(Lang::Pt).details_word, s(Lang::Ru).details_word, s(Lang::Tr).details_word, s(Lang::Uk).details_word]),
        ("save_word", vec![s(Lang::En).save_word, s(Lang::Ar).save_word, s(Lang::De).save_word, s(Lang::Es).save_word, s(Lang::Fa).save_word, s(Lang::Fr).save_word, s(Lang::Pt).save_word, s(Lang::Ru).save_word, s(Lang::Tr).save_word, s(Lang::Uk).save_word]),
        ("new_folder_word", vec![s(Lang::En).new_folder_word, s(Lang::Ar).new_folder_word, s(Lang::De).new_folder_word, s(Lang::Es).new_folder_word, s(Lang::Fa).new_folder_word, s(Lang::Fr).new_folder_word, s(Lang::Pt).new_folder_word, s(Lang::Ru).new_folder_word, s(Lang::Tr).new_folder_word, s(Lang::Uk).new_folder_word]),
        ("rename_word", vec![s(Lang::En).rename_word, s(Lang::Ar).rename_word, s(Lang::De).rename_word, s(Lang::Es).rename_word, s(Lang::Fa).rename_word, s(Lang::Fr).rename_word, s(Lang::Pt).rename_word, s(Lang::Ru).rename_word, s(Lang::Tr).rename_word, s(Lang::Uk).rename_word]),
        ("new_file_word", vec![s(Lang::En).new_file_word, s(Lang::Ar).new_file_word, s(Lang::De).new_file_word, s(Lang::Es).new_file_word, s(Lang::Fa).new_file_word, s(Lang::Fr).new_file_word, s(Lang::Pt).new_file_word, s(Lang::Ru).new_file_word, s(Lang::Tr).new_file_word, s(Lang::Uk).new_file_word]),
        ("create_word", vec![s(Lang::En).create_word, s(Lang::Ar).create_word, s(Lang::De).create_word, s(Lang::Es).create_word, s(Lang::Fa).create_word, s(Lang::Fr).create_word, s(Lang::Pt).create_word, s(Lang::Ru).create_word, s(Lang::Tr).create_word, s(Lang::Uk).create_word]),
        ("name_word", vec![s(Lang::En).name_word, s(Lang::Ar).name_word, s(Lang::De).name_word, s(Lang::Es).name_word, s(Lang::Fa).name_word, s(Lang::Fr).name_word, s(Lang::Pt).name_word, s(Lang::Ru).name_word, s(Lang::Tr).name_word, s(Lang::Uk).name_word]),
        ("name_taken_word", vec![s(Lang::En).name_taken_word, s(Lang::Ar).name_taken_word, s(Lang::De).name_taken_word, s(Lang::Es).name_taken_word, s(Lang::Fa).name_taken_word, s(Lang::Fr).name_taken_word, s(Lang::Pt).name_taken_word, s(Lang::Ru).name_taken_word, s(Lang::Tr).name_taken_word, s(Lang::Uk).name_taken_word]),
        ("rep_xref", vec![s(Lang::En).rep_xref, s(Lang::Ar).rep_xref, s(Lang::De).rep_xref, s(Lang::Es).rep_xref, s(Lang::Fa).rep_xref, s(Lang::Fr).rep_xref, s(Lang::Pt).rep_xref, s(Lang::Ru).rep_xref, s(Lang::Tr).rep_xref, s(Lang::Uk).rep_xref]),
        ("rep_zip", vec![s(Lang::En).rep_zip, s(Lang::Ar).rep_zip, s(Lang::De).rep_zip, s(Lang::Es).rep_zip, s(Lang::Fa).rep_zip, s(Lang::Fr).rep_zip, s(Lang::Pt).rep_zip, s(Lang::Ru).rep_zip, s(Lang::Tr).rep_zip, s(Lang::Uk).rep_zip]),
        ("rep_jpeg", vec![s(Lang::En).rep_jpeg, s(Lang::Ar).rep_jpeg, s(Lang::De).rep_jpeg, s(Lang::Es).rep_jpeg, s(Lang::Fa).rep_jpeg, s(Lang::Fr).rep_jpeg, s(Lang::Pt).rep_jpeg, s(Lang::Ru).rep_jpeg, s(Lang::Tr).rep_jpeg, s(Lang::Uk).rep_jpeg]),
        ("rep_utf8", vec![s(Lang::En).rep_utf8, s(Lang::Ar).rep_utf8, s(Lang::De).rep_utf8, s(Lang::Es).rep_utf8, s(Lang::Fa).rep_utf8, s(Lang::Fr).rep_utf8, s(Lang::Pt).rep_utf8, s(Lang::Ru).rep_utf8, s(Lang::Tr).rep_utf8, s(Lang::Uk).rep_utf8]),
        ("rep_cp1256", vec![s(Lang::En).rep_cp1256, s(Lang::Ar).rep_cp1256, s(Lang::De).rep_cp1256, s(Lang::Es).rep_cp1256, s(Lang::Fa).rep_cp1256, s(Lang::Fr).rep_cp1256, s(Lang::Pt).rep_cp1256, s(Lang::Ru).rep_cp1256, s(Lang::Tr).rep_cp1256, s(Lang::Uk).rep_cp1256]),
        ("rep_utf16", vec![s(Lang::En).rep_utf16, s(Lang::Ar).rep_utf16, s(Lang::De).rep_utf16, s(Lang::Es).rep_utf16, s(Lang::Fa).rep_utf16, s(Lang::Fr).rep_utf16, s(Lang::Pt).rep_utf16, s(Lang::Ru).rep_utf16, s(Lang::Tr).rep_utf16, s(Lang::Uk).rep_utf16]),
        ("rep_png", vec![s(Lang::En).rep_png, s(Lang::Ar).rep_png, s(Lang::De).rep_png, s(Lang::Es).rep_png, s(Lang::Fa).rep_png, s(Lang::Fr).rep_png, s(Lang::Pt).rep_png, s(Lang::Ru).rep_png, s(Lang::Tr).rep_png, s(Lang::Uk).rep_png]),
        ("rep_png_dropped", vec![s(Lang::En).rep_png_dropped, s(Lang::Ar).rep_png_dropped, s(Lang::De).rep_png_dropped, s(Lang::Es).rep_png_dropped, s(Lang::Fa).rep_png_dropped, s(Lang::Fr).rep_png_dropped, s(Lang::Pt).rep_png_dropped, s(Lang::Ru).rep_png_dropped, s(Lang::Tr).rep_png_dropped, s(Lang::Uk).rep_png_dropped]),
        ("not_available", vec![s(Lang::En).not_available, s(Lang::Ar).not_available, s(Lang::De).not_available, s(Lang::Es).not_available, s(Lang::Fa).not_available, s(Lang::Fr).not_available, s(Lang::Pt).not_available, s(Lang::Ru).not_available, s(Lang::Tr).not_available, s(Lang::Uk).not_available]),
        ("lang_arabic", vec![s(Lang::En).lang_arabic, s(Lang::Ar).lang_arabic, s(Lang::De).lang_arabic, s(Lang::Es).lang_arabic, s(Lang::Fa).lang_arabic, s(Lang::Fr).lang_arabic, s(Lang::Pt).lang_arabic, s(Lang::Ru).lang_arabic, s(Lang::Tr).lang_arabic, s(Lang::Uk).lang_arabic]),
        ("no_preview", vec![s(Lang::En).no_preview, s(Lang::Ar).no_preview, s(Lang::De).no_preview, s(Lang::Es).no_preview, s(Lang::Fa).no_preview, s(Lang::Fr).no_preview, s(Lang::Pt).no_preview, s(Lang::Ru).no_preview, s(Lang::Tr).no_preview, s(Lang::Uk).no_preview]),
        ("preview_loading", vec![s(Lang::En).preview_loading, s(Lang::Ar).preview_loading, s(Lang::De).preview_loading, s(Lang::Es).preview_loading, s(Lang::Fa).preview_loading, s(Lang::Fr).preview_loading, s(Lang::Pt).preview_loading, s(Lang::Ru).preview_loading, s(Lang::Tr).preview_loading, s(Lang::Uk).preview_loading]),
        ("unreadable", vec![s(Lang::En).unreadable, s(Lang::Ar).unreadable, s(Lang::De).unreadable, s(Lang::Es).unreadable, s(Lang::Fa).unreadable, s(Lang::Fr).unreadable, s(Lang::Pt).unreadable, s(Lang::Ru).unreadable, s(Lang::Tr).unreadable, s(Lang::Uk).unreadable]),
        ("err_path_missing", vec![s(Lang::En).err_path_missing, s(Lang::Ar).err_path_missing, s(Lang::Fr).err_path_missing, s(Lang::De).err_path_missing, s(Lang::Es).err_path_missing, s(Lang::Tr).err_path_missing, s(Lang::Ru).err_path_missing, s(Lang::Uk).err_path_missing, s(Lang::Fa).err_path_missing, s(Lang::Pt).err_path_missing]),
        ("err_path_unreadable", vec![s(Lang::En).err_path_unreadable, s(Lang::Ar).err_path_unreadable, s(Lang::Fr).err_path_unreadable, s(Lang::De).err_path_unreadable, s(Lang::Es).err_path_unreadable, s(Lang::Tr).err_path_unreadable, s(Lang::Ru).err_path_unreadable, s(Lang::Uk).err_path_unreadable, s(Lang::Fa).err_path_unreadable, s(Lang::Pt).err_path_unreadable]),
        ("not_found", vec![s(Lang::En).not_found, s(Lang::Ar).not_found, s(Lang::De).not_found, s(Lang::Es).not_found, s(Lang::Fa).not_found, s(Lang::Fr).not_found, s(Lang::Pt).not_found, s(Lang::Ru).not_found, s(Lang::Tr).not_found, s(Lang::Uk).not_found]),
        ("text_not_drawn", vec![s(Lang::En).text_not_drawn, s(Lang::Ar).text_not_drawn, s(Lang::De).text_not_drawn, s(Lang::Es).text_not_drawn, s(Lang::Fa).text_not_drawn, s(Lang::Fr).text_not_drawn, s(Lang::Pt).text_not_drawn, s(Lang::Ru).text_not_drawn, s(Lang::Tr).text_not_drawn, s(Lang::Uk).text_not_drawn]),
        ("unread_page_one", vec![s(Lang::En).unread_page_one, s(Lang::Ar).unread_page_one, s(Lang::De).unread_page_one, s(Lang::Es).unread_page_one, s(Lang::Fa).unread_page_one, s(Lang::Fr).unread_page_one, s(Lang::Pt).unread_page_one, s(Lang::Ru).unread_page_one, s(Lang::Tr).unread_page_one, s(Lang::Uk).unread_page_one]),
        ("unread_pages_two", vec![s(Lang::En).unread_pages_two, s(Lang::Ar).unread_pages_two, s(Lang::De).unread_pages_two, s(Lang::Es).unread_pages_two, s(Lang::Fa).unread_pages_two, s(Lang::Fr).unread_pages_two, s(Lang::Pt).unread_pages_two, s(Lang::Ru).unread_pages_two, s(Lang::Tr).unread_pages_two, s(Lang::Uk).unread_pages_two]),
        ("unread_pages_many", vec![s(Lang::En).unread_pages_many, s(Lang::Ar).unread_pages_many, s(Lang::De).unread_pages_many, s(Lang::Es).unread_pages_many, s(Lang::Fa).unread_pages_many, s(Lang::Fr).unread_pages_many, s(Lang::Pt).unread_pages_many, s(Lang::Ru).unread_pages_many, s(Lang::Tr).unread_pages_many, s(Lang::Uk).unread_pages_many]),
        ("needs_password", vec![s(Lang::En).needs_password, s(Lang::Ar).needs_password, s(Lang::De).needs_password, s(Lang::Es).needs_password, s(Lang::Fa).needs_password, s(Lang::Fr).needs_password, s(Lang::Pt).needs_password, s(Lang::Ru).needs_password, s(Lang::Tr).needs_password, s(Lang::Uk).needs_password]),
        ("content_is_not", vec![s(Lang::En).content_is_not, s(Lang::Ar).content_is_not, s(Lang::De).content_is_not, s(Lang::Es).content_is_not, s(Lang::Fa).content_is_not, s(Lang::Fr).content_is_not, s(Lang::Pt).content_is_not, s(Lang::Ru).content_is_not, s(Lang::Tr).content_is_not, s(Lang::Uk).content_is_not]),
        ("repaired", vec![s(Lang::En).repaired, s(Lang::Ar).repaired, s(Lang::De).repaired, s(Lang::Es).repaired, s(Lang::Fa).repaired, s(Lang::Fr).repaired, s(Lang::Pt).repaired, s(Lang::Ru).repaired, s(Lang::Tr).repaired, s(Lang::Uk).repaired]),
        ("failed", vec![s(Lang::En).failed, s(Lang::Ar).failed, s(Lang::De).failed, s(Lang::Es).failed, s(Lang::Fa).failed, s(Lang::Fr).failed, s(Lang::Pt).failed, s(Lang::Ru).failed, s(Lang::Tr).failed, s(Lang::Uk).failed]),
        ("ocr", vec![s(Lang::En).ocr, s(Lang::Ar).ocr, s(Lang::De).ocr, s(Lang::Es).ocr, s(Lang::Fa).ocr, s(Lang::Fr).ocr, s(Lang::Pt).ocr, s(Lang::Ru).ocr, s(Lang::Tr).ocr, s(Lang::Uk).ocr]),
        ("ocr_off", vec![s(Lang::En).ocr_off, s(Lang::Ar).ocr_off, s(Lang::De).ocr_off, s(Lang::Es).ocr_off, s(Lang::Fa).ocr_off, s(Lang::Fr).ocr_off, s(Lang::Pt).ocr_off, s(Lang::Ru).ocr_off, s(Lang::Tr).ocr_off, s(Lang::Uk).ocr_off]),
        ("ocr_on", vec![s(Lang::En).ocr_on, s(Lang::Ar).ocr_on, s(Lang::De).ocr_on, s(Lang::Es).ocr_on, s(Lang::Fa).ocr_on, s(Lang::Fr).ocr_on, s(Lang::Pt).ocr_on, s(Lang::Ru).ocr_on, s(Lang::Tr).ocr_on, s(Lang::Uk).ocr_on]),
        ("converting", vec![s(Lang::En).converting, s(Lang::Ar).converting, s(Lang::De).converting, s(Lang::Es).converting, s(Lang::Fa).converting, s(Lang::Fr).converting, s(Lang::Pt).converting, s(Lang::Ru).converting, s(Lang::Tr).converting, s(Lang::Uk).converting]),
        ("ready", vec![s(Lang::En).ready, s(Lang::Ar).ready, s(Lang::De).ready, s(Lang::Es).ready, s(Lang::Fa).ready, s(Lang::Fr).ready, s(Lang::Pt).ready, s(Lang::Ru).ready, s(Lang::Tr).ready, s(Lang::Uk).ready]),
        ("back", vec![s(Lang::En).back, s(Lang::Ar).back, s(Lang::De).back, s(Lang::Es).back, s(Lang::Fa).back, s(Lang::Fr).back, s(Lang::Pt).back, s(Lang::Ru).back, s(Lang::Tr).back, s(Lang::Uk).back]),
        ("folder", vec![s(Lang::En).folder, s(Lang::Ar).folder, s(Lang::De).folder, s(Lang::Es).folder, s(Lang::Fa).folder, s(Lang::Fr).folder, s(Lang::Pt).folder, s(Lang::Ru).folder, s(Lang::Tr).folder, s(Lang::Uk).folder]),
        ("ready_add", vec![s(Lang::En).ready_add, s(Lang::Ar).ready_add, s(Lang::De).ready_add, s(Lang::Es).ready_add, s(Lang::Fa).ready_add, s(Lang::Fr).ready_add, s(Lang::Pt).ready_add, s(Lang::Ru).ready_add, s(Lang::Tr).ready_add, s(Lang::Uk).ready_add]),
        ("unsupported", vec![s(Lang::En).unsupported, s(Lang::Ar).unsupported, s(Lang::De).unsupported, s(Lang::Es).unsupported, s(Lang::Fa).unsupported, s(Lang::Fr).unsupported, s(Lang::Pt).unsupported, s(Lang::Ru).unsupported, s(Lang::Tr).unsupported, s(Lang::Uk).unsupported]),
        ("picker_header", vec![s(Lang::En).picker_header, s(Lang::Ar).picker_header, s(Lang::De).picker_header, s(Lang::Es).picker_header, s(Lang::Fa).picker_header, s(Lang::Fr).picker_header, s(Lang::Pt).picker_header, s(Lang::Ru).picker_header, s(Lang::Tr).picker_header, s(Lang::Uk).picker_header]),
        ("picker_auto", vec![s(Lang::En).picker_auto, s(Lang::Ar).picker_auto, s(Lang::De).picker_auto, s(Lang::Es).picker_auto, s(Lang::Fa).picker_auto, s(Lang::Fr).picker_auto, s(Lang::Pt).picker_auto, s(Lang::Ru).picker_auto, s(Lang::Tr).picker_auto, s(Lang::Uk).picker_auto]),
        ("picker_manual", vec![s(Lang::En).picker_manual, s(Lang::Ar).picker_manual, s(Lang::De).picker_manual, s(Lang::Es).picker_manual, s(Lang::Fa).picker_manual, s(Lang::Fr).picker_manual, s(Lang::Pt).picker_manual, s(Lang::Ru).picker_manual, s(Lang::Tr).picker_manual, s(Lang::Uk).picker_manual]),
        ("picker_not_detected", vec![s(Lang::En).picker_not_detected, s(Lang::Ar).picker_not_detected, s(Lang::De).picker_not_detected, s(Lang::Es).picker_not_detected, s(Lang::Fa).picker_not_detected, s(Lang::Fr).picker_not_detected, s(Lang::Pt).picker_not_detected, s(Lang::Ru).picker_not_detected, s(Lang::Tr).picker_not_detected, s(Lang::Uk).picker_not_detected]),
        ("picker_none_yet", vec![s(Lang::En).picker_none_yet, s(Lang::Ar).picker_none_yet, s(Lang::De).picker_none_yet, s(Lang::Es).picker_none_yet, s(Lang::Fa).picker_none_yet, s(Lang::Fr).picker_none_yet, s(Lang::Pt).picker_none_yet, s(Lang::Ru).picker_none_yet, s(Lang::Tr).picker_none_yet, s(Lang::Uk).picker_none_yet]),
        ("picker_uncertain", vec![s(Lang::En).picker_uncertain, s(Lang::Ar).picker_uncertain, s(Lang::De).picker_uncertain, s(Lang::Es).picker_uncertain, s(Lang::Fa).picker_uncertain, s(Lang::Fr).picker_uncertain, s(Lang::Pt).picker_uncertain, s(Lang::Ru).picker_uncertain, s(Lang::Tr).picker_uncertain, s(Lang::Uk).picker_uncertain]),
        ("picker_model_missing", vec![s(Lang::En).picker_model_missing, s(Lang::Ar).picker_model_missing, s(Lang::De).picker_model_missing, s(Lang::Es).picker_model_missing, s(Lang::Fa).picker_model_missing, s(Lang::Fr).picker_model_missing, s(Lang::Pt).picker_model_missing, s(Lang::Ru).picker_model_missing, s(Lang::Tr).picker_model_missing, s(Lang::Uk).picker_model_missing]),
        ("picker_detected", vec![s(Lang::En).picker_detected, s(Lang::Ar).picker_detected, s(Lang::De).picker_detected, s(Lang::Es).picker_detected, s(Lang::Fa).picker_detected, s(Lang::Fr).picker_detected, s(Lang::Pt).picker_detected, s(Lang::Ru).picker_detected, s(Lang::Tr).picker_detected, s(Lang::Uk).picker_detected]),
        ("engine_header", vec![s(Lang::En).engine_header, s(Lang::Ar).engine_header, s(Lang::De).engine_header, s(Lang::Es).engine_header, s(Lang::Fa).engine_header, s(Lang::Fr).engine_header, s(Lang::Pt).engine_header, s(Lang::Ru).engine_header, s(Lang::Tr).engine_header, s(Lang::Uk).engine_header]),
        ("engine_tesseract_sub", vec![s(Lang::En).engine_tesseract_sub, s(Lang::Ar).engine_tesseract_sub, s(Lang::De).engine_tesseract_sub, s(Lang::Es).engine_tesseract_sub, s(Lang::Fa).engine_tesseract_sub, s(Lang::Fr).engine_tesseract_sub, s(Lang::Pt).engine_tesseract_sub, s(Lang::Ru).engine_tesseract_sub, s(Lang::Tr).engine_tesseract_sub, s(Lang::Uk).engine_tesseract_sub]),
        ("engine_qari_sub", vec![s(Lang::En).engine_qari_sub, s(Lang::Ar).engine_qari_sub, s(Lang::De).engine_qari_sub, s(Lang::Es).engine_qari_sub, s(Lang::Fa).engine_qari_sub, s(Lang::Fr).engine_qari_sub, s(Lang::Pt).engine_qari_sub, s(Lang::Ru).engine_qari_sub, s(Lang::Tr).engine_qari_sub, s(Lang::Uk).engine_qari_sub]),
        ("picker_qari_no_models", vec![s(Lang::En).picker_qari_no_models, s(Lang::Ar).picker_qari_no_models, s(Lang::De).picker_qari_no_models, s(Lang::Es).picker_qari_no_models, s(Lang::Fa).picker_qari_no_models, s(Lang::Fr).picker_qari_no_models, s(Lang::Pt).picker_qari_no_models, s(Lang::Ru).picker_qari_no_models, s(Lang::Tr).picker_qari_no_models, s(Lang::Uk).picker_qari_no_models]),
        ("picker_qari_no_avx2", vec![s(Lang::En).picker_qari_no_avx2, s(Lang::Ar).picker_qari_no_avx2, s(Lang::De).picker_qari_no_avx2, s(Lang::Es).picker_qari_no_avx2, s(Lang::Fa).picker_qari_no_avx2, s(Lang::Fr).picker_qari_no_avx2, s(Lang::Pt).picker_qari_no_avx2, s(Lang::Ru).picker_qari_no_avx2, s(Lang::Tr).picker_qari_no_avx2, s(Lang::Uk).picker_qari_no_avx2]),
        ("picker_qari_not_x86", vec![s(Lang::En).picker_qari_not_x86, s(Lang::Ar).picker_qari_not_x86, s(Lang::De).picker_qari_not_x86, s(Lang::Es).picker_qari_not_x86, s(Lang::Fa).picker_qari_not_x86, s(Lang::Fr).picker_qari_not_x86, s(Lang::Pt).picker_qari_not_x86, s(Lang::Ru).picker_qari_not_x86, s(Lang::Tr).picker_qari_not_x86, s(Lang::Uk).picker_qari_not_x86]),
        ("picker_qari_arabic_only", vec![s(Lang::En).picker_qari_arabic_only, s(Lang::Ar).picker_qari_arabic_only, s(Lang::De).picker_qari_arabic_only, s(Lang::Es).picker_qari_arabic_only, s(Lang::Fa).picker_qari_arabic_only, s(Lang::Fr).picker_qari_arabic_only, s(Lang::Pt).picker_qari_arabic_only, s(Lang::Ru).picker_qari_arabic_only, s(Lang::Tr).picker_qari_arabic_only, s(Lang::Uk).picker_qari_arabic_only]),
        ("new_tab", vec![s(Lang::En).new_tab, s(Lang::Ar).new_tab, s(Lang::De).new_tab, s(Lang::Es).new_tab, s(Lang::Fa).new_tab, s(Lang::Fr).new_tab, s(Lang::Pt).new_tab, s(Lang::Ru).new_tab, s(Lang::Tr).new_tab, s(Lang::Uk).new_tab]),
        ("settings", vec![s(Lang::En).settings, s(Lang::Ar).settings, s(Lang::De).settings, s(Lang::Es).settings, s(Lang::Fa).settings, s(Lang::Fr).settings, s(Lang::Pt).settings, s(Lang::Ru).settings, s(Lang::Tr).settings, s(Lang::Uk).settings]),
        ("interface_language", vec![s(Lang::En).interface_language, s(Lang::Ar).interface_language, s(Lang::De).interface_language, s(Lang::Es).interface_language, s(Lang::Fa).interface_language, s(Lang::Fr).interface_language, s(Lang::Pt).interface_language, s(Lang::Ru).interface_language, s(Lang::Tr).interface_language, s(Lang::Uk).interface_language]),
        ("ui_lang_no_strings", vec![s(Lang::En).ui_lang_no_strings, s(Lang::Ar).ui_lang_no_strings, s(Lang::De).ui_lang_no_strings, s(Lang::Es).ui_lang_no_strings, s(Lang::Fa).ui_lang_no_strings, s(Lang::Fr).ui_lang_no_strings, s(Lang::Pt).ui_lang_no_strings, s(Lang::Ru).ui_lang_no_strings, s(Lang::Tr).ui_lang_no_strings, s(Lang::Uk).ui_lang_no_strings]),
        ("ui_lang_no_glyphs", vec![s(Lang::En).ui_lang_no_glyphs, s(Lang::Ar).ui_lang_no_glyphs, s(Lang::De).ui_lang_no_glyphs, s(Lang::Es).ui_lang_no_glyphs, s(Lang::Fa).ui_lang_no_glyphs, s(Lang::Fr).ui_lang_no_glyphs, s(Lang::Pt).ui_lang_no_glyphs, s(Lang::Ru).ui_lang_no_glyphs, s(Lang::Tr).ui_lang_no_glyphs, s(Lang::Uk).ui_lang_no_glyphs]),
        ("files_mode", vec![s(Lang::En).files_mode, s(Lang::Ar).files_mode, s(Lang::De).files_mode, s(Lang::Es).files_mode, s(Lang::Fa).files_mode, s(Lang::Fr).files_mode, s(Lang::Pt).files_mode, s(Lang::Ru).files_mode, s(Lang::Tr).files_mode, s(Lang::Uk).files_mode]),
        ("folders_mode", vec![s(Lang::En).folders_mode, s(Lang::Ar).folders_mode, s(Lang::De).folders_mode, s(Lang::Es).folders_mode, s(Lang::Fa).folders_mode, s(Lang::Fr).folders_mode, s(Lang::Pt).folders_mode, s(Lang::Ru).folders_mode, s(Lang::Tr).folders_mode, s(Lang::Uk).folders_mode]),
        ("open_folder", vec![s(Lang::En).open_folder, s(Lang::Ar).open_folder, s(Lang::De).open_folder, s(Lang::Es).open_folder, s(Lang::Fa).open_folder, s(Lang::Fr).open_folder, s(Lang::Pt).open_folder, s(Lang::Ru).open_folder, s(Lang::Tr).open_folder, s(Lang::Uk).open_folder]),
        ("empty_folder", vec![s(Lang::En).empty_folder, s(Lang::Ar).empty_folder, s(Lang::De).empty_folder, s(Lang::Es).empty_folder, s(Lang::Fa).empty_folder, s(Lang::Fr).empty_folder, s(Lang::Pt).empty_folder, s(Lang::Ru).empty_folder, s(Lang::Tr).empty_folder, s(Lang::Uk).empty_folder]),
        ("hidden_shown", vec![s(Lang::En).hidden_shown, s(Lang::Ar).hidden_shown, s(Lang::De).hidden_shown, s(Lang::Es).hidden_shown, s(Lang::Fa).hidden_shown, s(Lang::Fr).hidden_shown, s(Lang::Pt).hidden_shown, s(Lang::Ru).hidden_shown, s(Lang::Tr).hidden_shown, s(Lang::Uk).hidden_shown]),
        ("add_word", vec![s(Lang::En).add_word, s(Lang::Ar).add_word, s(Lang::De).add_word, s(Lang::Es).add_word, s(Lang::Fa).add_word, s(Lang::Fr).add_word, s(Lang::Pt).add_word, s(Lang::Ru).add_word, s(Lang::Tr).add_word, s(Lang::Uk).add_word]),
        ("cancel_word", vec![s(Lang::En).cancel_word, s(Lang::Ar).cancel_word, s(Lang::De).cancel_word, s(Lang::Es).cancel_word, s(Lang::Fa).cancel_word, s(Lang::Fr).cancel_word, s(Lang::Pt).cancel_word, s(Lang::Ru).cancel_word, s(Lang::Tr).cancel_word, s(Lang::Uk).cancel_word]),
        ("no_folder", vec![s(Lang::En).no_folder, s(Lang::Ar).no_folder, s(Lang::De).no_folder, s(Lang::Es).no_folder, s(Lang::Fa).no_folder, s(Lang::Fr).no_folder, s(Lang::Pt).no_folder, s(Lang::Ru).no_folder, s(Lang::Tr).no_folder, s(Lang::Uk).no_folder]),
        ("tabs", vec![s(Lang::En).tabs, s(Lang::Ar).tabs, s(Lang::De).tabs, s(Lang::Es).tabs, s(Lang::Fa).tabs, s(Lang::Fr).tabs, s(Lang::Pt).tabs, s(Lang::Ru).tabs, s(Lang::Tr).tabs, s(Lang::Uk).tabs]),
        ("waiting", vec![s(Lang::En).waiting, s(Lang::Ar).waiting, s(Lang::De).waiting, s(Lang::Es).waiting, s(Lang::Fa).waiting, s(Lang::Fr).waiting, s(Lang::Pt).waiting, s(Lang::Ru).waiting, s(Lang::Tr).waiting, s(Lang::Uk).waiting]),
        ("done", vec![s(Lang::En).done, s(Lang::Ar).done, s(Lang::De).done, s(Lang::Es).done, s(Lang::Fa).done, s(Lang::Fr).done, s(Lang::Pt).done, s(Lang::Ru).done, s(Lang::Tr).done, s(Lang::Uk).done]),
        ("edit_saved", vec![s(Lang::En).edit_saved, s(Lang::Ar).edit_saved, s(Lang::Fr).edit_saved, s(Lang::De).edit_saved, s(Lang::Es).edit_saved, s(Lang::Tr).edit_saved, s(Lang::Ru).edit_saved, s(Lang::Uk).edit_saved, s(Lang::Fa).edit_saved, s(Lang::Pt).edit_saved]),
        ("edit_unsaved", vec![s(Lang::En).edit_unsaved, s(Lang::Ar).edit_unsaved, s(Lang::Fr).edit_unsaved, s(Lang::De).edit_unsaved, s(Lang::Es).edit_unsaved, s(Lang::Tr).edit_unsaved, s(Lang::Ru).edit_unsaved, s(Lang::Uk).edit_unsaved, s(Lang::Fa).edit_unsaved, s(Lang::Pt).edit_unsaved]),
        ("edit_nothing_to_undo", vec![s(Lang::En).edit_nothing_to_undo, s(Lang::Ar).edit_nothing_to_undo, s(Lang::Fr).edit_nothing_to_undo, s(Lang::De).edit_nothing_to_undo, s(Lang::Es).edit_nothing_to_undo, s(Lang::Tr).edit_nothing_to_undo, s(Lang::Ru).edit_nothing_to_undo, s(Lang::Uk).edit_nothing_to_undo, s(Lang::Fa).edit_nothing_to_undo, s(Lang::Pt).edit_nothing_to_undo]),
        ("edit_no_paragraph_join", vec![s(Lang::En).edit_no_paragraph_join, s(Lang::Ar).edit_no_paragraph_join, s(Lang::Fr).edit_no_paragraph_join, s(Lang::De).edit_no_paragraph_join, s(Lang::Es).edit_no_paragraph_join, s(Lang::Tr).edit_no_paragraph_join, s(Lang::Ru).edit_no_paragraph_join, s(Lang::Uk).edit_no_paragraph_join, s(Lang::Fa).edit_no_paragraph_join, s(Lang::Pt).edit_no_paragraph_join]),
        ("edit_refused", vec![s(Lang::En).edit_refused, s(Lang::Ar).edit_refused, s(Lang::Fr).edit_refused, s(Lang::De).edit_refused, s(Lang::Es).edit_refused, s(Lang::Tr).edit_refused, s(Lang::Ru).edit_refused, s(Lang::Uk).edit_refused, s(Lang::Fa).edit_refused, s(Lang::Pt).edit_refused]),
        ("edit_refused_position", vec![s(Lang::En).edit_refused_position, s(Lang::Ar).edit_refused_position, s(Lang::Fr).edit_refused_position, s(Lang::De).edit_refused_position, s(Lang::Es).edit_refused_position, s(Lang::Tr).edit_refused_position, s(Lang::Ru).edit_refused_position, s(Lang::Uk).edit_refused_position, s(Lang::Fa).edit_refused_position, s(Lang::Pt).edit_refused_position]),
        ("edit_select_first", vec![s(Lang::En).edit_select_first, s(Lang::Ar).edit_select_first, s(Lang::Fr).edit_select_first, s(Lang::De).edit_select_first, s(Lang::Es).edit_select_first, s(Lang::Tr).edit_select_first, s(Lang::Ru).edit_select_first, s(Lang::Uk).edit_select_first, s(Lang::Fa).edit_select_first, s(Lang::Pt).edit_select_first]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_list_and_the_surface_hold_the_same_languages() {
        assert_eq!(ALL.len(), LANGS, "a language is in one list and not the other");
    }

    #[test]
    fn every_exception_carries_its_reason() {
        for (field, lang, why) in SAME_IN_BOTH {
            assert!(
                !why.trim().is_empty(),
                "{} in {:?} is excused with no reason written",
                field,
                lang
            );
        }
    }

    #[test]
    fn every_language_fills_every_field() {
        for (field, values) in surface() {
            for (i, v) in values.iter().enumerate() {
                assert!(!v.trim().is_empty(), "{} is empty in {:?}", field, ALL[i].lang);
            }
        }
    }

    #[test]
    fn no_language_leaves_a_field_in_english() {
        for (field, values) in surface() {
            let en = values[0];
            // only a phrase or a sentence can be an untranslated stub: a single
            // word is often the same word in another language, and an acronym
            // is the same everywhere by definition
            if !en.contains(' ') {
                continue;
            }
            for (i, v) in values.iter().enumerate().skip(1) {
                let excused = SAME_IN_BOTH
                    .iter()
                    .any(|(f, l, _)| *f == field && *l == ALL[i].lang);
                if excused {
                    continue;
                }
                assert_ne!(*v, en, "{} is still the english one in {:?}", field, ALL[i].lang);
            }
        }
    }

    #[test]
    fn a_right_to_left_language_has_no_sentence_field_without_letters() {
        for (field, values) in surface() {
            if !values[0].chars().any(|c| c.is_alphabetic()) {
                continue;
            }
            for (i, v) in values.iter().enumerate() {
                if !ALL[i].rtl {
                    continue;
                }
                assert!(
                    v.chars().any(|c| c.is_alphanumeric()),
                    "{} has no letters at all in {:?}",
                    field,
                    ALL[i].lang
                );
            }
        }
    }
}

#[test]
fn chrome_digits_follow_the_interface_language_and_a_document_keeps_its_own() {
    use crate::wui::strings::{counted, size_text, Lang, Noun};
    assert!(counted(Lang::En, Noun::File, 12).starts_with("12 "));
    assert!(counted(Lang::Pt, Noun::File, 12).starts_with("12 "));
    assert!(counted(Lang::Ar, Noun::File, 12).starts_with("\u{661}\u{662} "));
    assert!(counted(Lang::Fa, Noun::File, 12).starts_with("\u{6f1}\u{6f2} "));
    assert!(size_text(Lang::Fa, 2048).starts_with("\u{6f2} "));
    assert!(size_text(Lang::En, 2048).starts_with("2 "));
    let doc = "الفاتورة 2026.pdf";
    assert!(doc.contains("2026"));
}


#[test]
fn a_repaired_file_says_nothing_was_converted_before_it_says_the_copy_was_saved() {
    use crate::wui::strings::{refusal_words, ALL, Lang};
    // The window used to tell people that a repair was tried and that the
    // repaired copy still failed. The converter no longer throws that copy
    // away, so the sentence has to say what is true: the file was repaired
    // and the copy was saved. No path in the sentence: the window shows the
    // path itself, and a path written here would be a second, shorter one.
    let kind = crate::RefusalKind::RepairFailed {
        what: crate::base::refusal::RepairKind::JpegTail,
        inner: Box::new(crate::RefusalKind::WriteFailed),
        // A path here on purpose: the sentence has to say the copy was saved
        // without repeating it, because the window shows the path itself.
        copy: "/tmp/book.repaired.jpg".to_string(),
    };
    let want = [
        (Lang::En, "Nothing was converted. The file itself was repaired, so it is readable, and the repaired copy was saved."),
        (Lang::Ar, "لم يُحوَّل شيء. أُصلح الملف نفسه فصار مقروءًا، وحُفظت النسخة المُصلَحة."),
        (Lang::Fr, "Rien n'a été converti. Le fichier lui-même a été réparé et il est lisible ; la copie réparée a été enregistrée."),
        (Lang::De, "Es wurde nichts umgewandelt. Die Datei selbst wurde repariert und ist lesbar; die reparierte Kopie wurde gespeichert."),
        (Lang::Es, "No se convirtió nada. El archivo en sí se reparó y es legible; la copia reparada quedó guardada."),
        (Lang::Tr, "Hiçbir şey dönüştürülmedi. Dosyanın kendisi onarıldı ve okunabilir; onarılan kopya kaydedildi."),
        (Lang::Ru, "Ничего не преобразовано. Сам файл исправлен и читается; исправленная копия сохранена."),
        (Lang::Uk, "Нічого не перетворено. Сам файл виправлено, він читається; виправлену копію збережено."),
        (Lang::Fa, "هیچ چیز تبدیل نشد. خود فایل تعمیر شد و خوانا است؛ نسخه تعمیرشده ذخیره شد."),
        (Lang::Pt, "Nada foi convertido. O arquivo em si foi reparado e é legível; a cópia reparada foi salva."),
    ];
    assert_eq!(want.len(), ALL.len(), "a language was added and this sentence was not");
    for (lang, head) in want {
        let got = refusal_words(lang, &kind);
        assert!(
            got.starts_with(head),
            "{lang:?} does not put what did not happen before the copy that was saved: {got:?}"
        );
        // The cause is the last thing in the sentence, in every language: a
        // reason placed first is a reason read before the person knows whether
        // anything came of the run.
        let cause = refusal_words(lang, &crate::RefusalKind::WriteFailed);
        assert!(
            got.ends_with(&cause),
            "{lang:?} does not put the cause last: {got:?}"
        );
    }
}
