//! Two offsets in a zip64 archive are a u64 from the file, cast to usize and then added to.
//! In a debug build the add overflowed and panicked; in release it wrapped to an inverted
//! range and the read was refused. Both must now be refused in every build, with no panic.

use sigha_formats::zip::{Archive, Limits};

fn limits() -> Limits {
    Limits { max_entries: 100, max_entry_bytes: 1 << 20, max_total_bytes: 1 << 22 }
}

fn eocd(count: u16, size: u32, off: u32) -> Vec<u8> {
    let mut v = b"PK\x05\x06".to_vec();
    v.extend([0, 0, 0, 0]);
    v.extend(count.to_le_bytes());
    v.extend(count.to_le_bytes());
    v.extend(size.to_le_bytes());
    v.extend(off.to_le_bytes());
    v.extend([0, 0]);
    v
}

#[test]
fn a_zip64_record_offset_near_the_top_of_the_range_is_refused() {
    let mut v = vec![0u8; 20];
    v[..4].copy_from_slice(b"PK\x06\x07");
    v[8..16].copy_from_slice(&(u64::MAX - 1).to_le_bytes());
    v.extend(eocd(1, 46, u32::MAX));
    assert!(Archive::open(&v, limits()).is_err());
}

#[test]
fn a_zip64_local_offset_near_the_top_of_the_range_is_refused_on_read() {
    let mut c = b"PK\x01\x02".to_vec();
    c.extend([20, 0, 20, 0, 0, 0, 0, 0]);
    c.extend([0; 8]); // time, date, crc
    c.extend(5u32.to_le_bytes());
    c.extend(5u32.to_le_bytes());
    c.extend(1u16.to_le_bytes()); // name length
    c.extend(12u16.to_le_bytes()); // extra length
    c.extend(0u16.to_le_bytes()); // comment length
    c.extend([0; 8]); // disk, attributes
    c.extend(u32::MAX.to_le_bytes()); // local offset: look in the zip64 extra
    c.extend(b"a");
    c.extend(1u16.to_le_bytes());
    c.extend(8u16.to_le_bytes());
    c.extend((u64::MAX - 1).to_le_bytes());
    let mut v = c.clone();
    v.extend(eocd(1, c.len() as u32, 0));
    let mut a = Archive::open(&v, limits()).expect("the directory itself is well formed");
    assert!(a.read(0).is_err());
}
