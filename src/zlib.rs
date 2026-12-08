











pub fn zlib(input: &[u8]) -> Vec<u8> {
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    let mut out = Vec::with_capacity(input.len() / 2 + 16);
    out.extend_from_slice(&[0x78, 0x9c]);
    out.extend_from_slice(&crate::formats::deflate::deflate(input));
    out.extend_from_slice(&adler32(input).to_be_bytes());
    out
}



pub fn unzlib(data: &[u8]) -> Result<Vec<u8>, String> {
    unzlib_within(data, 1 << 30)
}




pub fn unzlib_within(data: &[u8], most: usize) -> Result<Vec<u8>, String> {
    
    
    
    
    
    crate::core::deflate::inflate::zlib_inflate(data, Some(most))
        .map_err(|e| format!("zlib: {}", e.message()))
}


pub fn adler32(data: &[u8]) -> u32 {
    crate::core::deflate::inflate::adler32(data)
}

