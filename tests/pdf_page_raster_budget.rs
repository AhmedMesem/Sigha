//! The page raster budget is asked before the page's pixels are reserved.
//!
//! A page's size is `/MediaBox` and its scale is the dpi asked for, and neither
//! has a limit of its own: a hundred thousand points square at 72 dpi is
//! 200,000 by 200,000 pixels, 120,000,000,000 bytes of RGB for a document that
//! carries no content at all. `MAX_RENDER_BYTES` at `src/pdf_raster.rs:2219` is
//! asked before `vec![255u8; needed]`, and this is the site in this file that
//! decides: the picture budget at `:843` is dominated by the decoder's 80
//! megapixel limit and only chooses the message.
//!
//! Call path: `fileconv in.pdf out.png` -> `src/lib.rs:1079` ->
//! `pdf_read::render_pages` -> `Doc::render`.
//!
//! `VmPeak` is the observable, and it needs its own process: it is per process
//! and never comes back down, so two measurements in one binary are one
//! observation. This file holds one test.

#![cfg(target_os = "linux")]

const BOUND: u64 = 100 * 1024 * 1024;

fn peak_vm_bytes() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmPeak:") {
            let kb: u64 = rest.trim().trim_end_matches(" kB").trim().parse().unwrap_or(0);
            return kb * 1024;
        }
    }
    0
}

/// One page, no content, a media box the document declares.
fn page(box_pt: u32) -> Vec<u8> {
    let objs = [
        "<</Type/Catalog/Pages 2 0 R>>".to_string(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
        format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 {box_pt} {box_pt}]/Resources<<>>>>"),
    ];
    let mut out = String::from("%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (n, body) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.push_str(&format!("{} 0 obj\n{body}\nendobj\n", n + 1));
    }
    let xref = out.len();
    out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1));
    for off in offsets {
        out.push_str(&format!("{off:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n",
        objs.len() + 1
    ));
    out.into_bytes()
}

#[test]
fn a_page_whose_declared_size_is_past_the_budget_is_not_reserved() {
    let dir = std::env::temp_dir().join(format!("sigha-page-budget-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let input = dir.join("huge.pdf");
    let out_dir = dir.join("out");
    std::fs::write(&input, page(200_000)).expect("the document");

    let before = peak_vm_bytes();
    let made = fileconv::pdf_read::render_pages(
        &input.to_string_lossy(),
        &out_dir.to_string_lossy(),
        "p",
        "png",
        72,
    );
    let grew = peak_vm_bytes().saturating_sub(before);
    let _ = std::fs::remove_dir_all(&dir);

    let why = match made {
        Ok(made) => {
            let pages: Vec<(usize, String)> = made.iter().map(|o| (o.page, o.file.clone())).collect();
            panic!("a 200000 by 200000 page was drawn: {pages:?}")
        }
        Err(e) => e,
    };
    assert!(
        why.contains("page 1 is 200000x200000 px at 72 dpi, too large to render"),
        "the refusal is not the budget's: {why}"
    );
    assert!(grew < BOUND, "the refusal reserved {grew} bytes before refusing");
}
