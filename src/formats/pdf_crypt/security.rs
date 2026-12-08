















use super::aes::{cbc_decrypt_padded, cbc_encrypt_nopad};
use super::md5::md5;
use super::rc4::rc4;
use super::sha2::{sha256, sha384, sha512};
use crate::formats::Error;


type ObjectId = (u32, u16);

type Result<T> = core::result::Result<T, Error>;


const PADDING: [u8; 32] = [
    0x28, 0xbf, 0x4e, 0x5e, 0x4e, 0x75, 0x8a, 0x41, 0x64, 0x00, 0x4e, 0x56, 0xff, 0xfa, 0x01, 0x08,
    0x2e, 0x2e, 0x00, 0xb6, 0xd0, 0x68, 0x3e, 0x80, 0x2f, 0x0c, 0xa9, 0xfe, 0x64, 0x53, 0x69, 0x7a,
];


#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    
    None,
    
    Rc4,
    
    Aes128,
    
    Aes256,
}



#[derive(Clone, Debug)]
pub struct EncryptionParams {
    
    pub revision: u8,
    
    pub key_bits: usize,
    
    pub p: i32,
    
    pub o: Vec<u8>,
    
    pub u: Vec<u8>,
    
    pub ue: Vec<u8>,
    
    pub oe: Vec<u8>,
    
    pub id0: Vec<u8>,
    
    pub encrypt_metadata: bool,
    pub stream_method: Method,
    pub string_method: Method,
}

fn pad_password(password: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let n = password.len().min(32);
    out[..n].copy_from_slice(&password[..n]);
    if n < 32 {
        out[n..].copy_from_slice(&PADDING[..32 - n]);
    }
    out
}

fn key_len(params: &EncryptionParams) -> usize {
    if params.revision == 2 {
        return 5;
    }
    (params.key_bits / 8).clamp(5, 16)
}





fn iterate_md5(digest: [u8; 16], iterations: usize, len: usize) -> Vec<u8> {
    let mut digest = digest;
    for _ in 0..iterations {
        digest = md5(&digest[..len]);
    }
    digest[..len].to_vec()
}


fn file_key_r2_r4(params: &EncryptionParams, password: &[u8]) -> Vec<u8> {
    let mut input = Vec::with_capacity(32 + 32 + 4 + params.id0.len() + 4);
    input.extend_from_slice(&pad_password(password));
    input.extend_from_slice(&params.o[..params.o.len().min(32)]);
    input.extend_from_slice(&params.p.to_le_bytes());
    input.extend_from_slice(&params.id0);
    if params.revision >= 4 && !params.encrypt_metadata {
        input.extend_from_slice(&[0xff, 0xff, 0xff, 0xff]);
    }
    let iterations = if params.revision >= 3 { 50 } else { 0 };
    iterate_md5(md5(&input), iterations, key_len(params))
}


fn compute_u_r2_r4(params: &EncryptionParams, key: &[u8]) -> Vec<u8> {
    if params.revision == 2 {
        return rc4(key, &PADDING).to_vec();
    }
    let mut input = Vec::with_capacity(32 + params.id0.len());
    input.extend_from_slice(&PADDING);
    input.extend_from_slice(&params.id0);
    let mut value = md5(&input).to_vec();
    value = rc4(key, &value);
    for i in 1..=19u8 {
        let round_key: Vec<u8> = key.iter().map(|k| k ^ i).collect();
        value = rc4(&round_key, &value);
    }
    
    value.resize(32, 0);
    value
}



fn user_password_from_owner_r2_r4(params: &EncryptionParams, owner: &[u8]) -> Vec<u8> {
    
    
    let iterations = if params.revision >= 3 { 50 } else { 0 };
    let key = iterate_md5(md5(&pad_password(owner)), iterations, key_len(params));
    let key = key.as_slice();
    let mut value = params.o[..params.o.len().min(32)].to_vec();
    if params.revision == 2 {
        return rc4(key, &value);
    }
    for i in (0..=19u8).rev() {
        let round_key: Vec<u8> = key.iter().map(|k| k ^ i).collect();
        value = rc4(&round_key, &value);
    }
    value
}





fn hash_2b(password: &[u8], salt: &[u8], udata: &[u8]) -> Vec<u8> {
    let mut k = sha256(&[password, salt, udata].concat()).to_vec();
    let mut rounds = 0usize;
    loop {
        
        
        let mut k1 = Vec::with_capacity((password.len() + k.len() + udata.len()) * 64);
        for _ in 0..64 {
            k1.extend_from_slice(password);
            k1.extend_from_slice(&k);
            k1.extend_from_slice(udata);
        }
        let Some(e) = cbc_encrypt_nopad(&k[..16], &k[16..32], &k1) else {
            return k[..32].to_vec();
        };
        let selector: u32 = e[..16].iter().map(|&b| b as u32).sum::<u32>() % 3;
        k = match selector {
            0 => sha256(&e).to_vec(),
            1 => sha384(&e).to_vec(),
            _ => sha512(&e).to_vec(),
        };
        rounds += 1;
        
        
        if rounds >= 64 && (e[e.len() - 1] as usize) <= rounds - 32 {
            break;
        }
    }
    k[..32].to_vec()
}


fn hash_2a(password: &[u8], salt: &[u8], udata: &[u8]) -> Vec<u8> {
    sha256(&[password, salt, udata].concat()).to_vec()
}


fn unwrap_file_key(wrapped: &[u8], intermediate: &[u8]) -> Option<Vec<u8>> {
    if wrapped.len() != 32 || intermediate.len() < 32 {
        return None;
    }
    let aes = super::aes::Aes::new(&intermediate[..32])?;
    let mut first = [0u8; 16];
    first.copy_from_slice(&wrapped[..16]);
    let mut second = [0u8; 16];
    second.copy_from_slice(&wrapped[16..32]);
    
    
    
    let head = aes.decrypt_block(&first);
    let tail = aes.decrypt_block(&second);
    let mut key = Vec::with_capacity(32);
    key.extend_from_slice(&head);
    for i in 0..16 {
        key.push(tail[i] ^ first[i]);
    }
    Some(key)
}


#[derive(Clone, Debug)]
pub struct Decryptor {
    key: Vec<u8>,
    revision: u8,
    stream_method: Method,
    string_method: Method,
    encrypt_metadata: bool,
}

impl EncryptionParams {
    
    
    pub fn decryptor(&self, password: &[u8]) -> Option<Decryptor> {
        if self.revision >= 5 {
            return self.decryptor_r5_r6(password);
        }
        let key = file_key_r2_r4(self, password);
        let candidate = compute_u_r2_r4(self, &key);
        let len = if self.revision == 2 { 32 } else { 16 };
        let matches = candidate.len() >= len
            && self.u.len() >= len
            && candidate[..len] == self.u[..len];
        let file_key = if matches {
            key
        } else if !self.o.is_empty() {
            let user = user_password_from_owner_r2_r4(self, password);
            let key = file_key_r2_r4(self, &user);
            let candidate = compute_u_r2_r4(self, &key);
            let len = if self.revision == 2 { 32 } else { 16 };
            if candidate.len() >= len && self.u.len() >= len && candidate[..len] == self.u[..len] {
                key
            } else {
                return None;
            }
        } else {
            return None;
        };
        Some(Decryptor {
            key: file_key,
            revision: self.revision,
            stream_method: self.stream_method,
            string_method: self.string_method,
            encrypt_metadata: self.encrypt_metadata,
        })
    }
}

impl EncryptionParams {
    
    
    
    fn decryptor_r5_r6(&self, password: &[u8]) -> Option<Decryptor> {
        let password = &password[..password.len().min(127)];
        let udata = &self.u[..self.u.len().min(48)];
        let hash = |salt: &[u8], udata: &[u8]| {
            if self.revision == 5 {
                hash_2a(password, salt, udata)
            } else {
                hash_2b(password, salt, udata)
            }
        };
        let file_key = if self.u.len() >= 48
            && hash(&self.u[32..40], b"")[..32] == self.u[..32]
        {
            let intermediate = hash(&self.u[40..48], b"");
            unwrap_file_key(&self.ue, &intermediate)?
        } else if self.o.len() >= 48
            && hash(&self.o[32..40], udata)[..32] == self.o[..32]
        {
            let intermediate = hash(&self.o[40..48], udata);
            unwrap_file_key(&self.oe, &intermediate)?
        } else {
            return None;
        };
        Some(Decryptor {
            key: file_key,
            revision: self.revision,
            stream_method: self.stream_method,
            string_method: self.string_method,
            encrypt_metadata: self.encrypt_metadata,
        })
    }
}

impl Decryptor {
    pub fn stream_method(&self) -> Method {
        self.stream_method
    }

    
    pub fn encrypt_metadata(&self) -> bool {
        self.encrypt_metadata
    }

    
    fn object_key(&self, id: ObjectId, aes: bool) -> Vec<u8> {
        if self.revision >= 5 {
            return self.key.clone();
        }
        let mut input = self.key.clone();
        let number = id.0.to_le_bytes();
        input.extend_from_slice(&number[..3]);
        let generation = id.1.to_le_bytes();
        input.extend_from_slice(&generation[..2]);
        if aes {
            input.extend_from_slice(b"sAlT");
        }
        let digest = md5(&input);
        let len = (self.key.len() + 5).min(16);
        digest[..len].to_vec()
    }

    
    pub fn decrypt(&self, id: ObjectId, data: &[u8], method: Method) -> Result<Vec<u8>> {
        match method {
            Method::None => Ok(data.to_vec()),
            Method::Rc4 => Ok(rc4(&self.object_key(id, false), data)),
            Method::Aes128 | Method::Aes256 => {
                if data.len() < 16 || (data.len() - 16) % 16 != 0 {
                    return Err(Error::Pdf(format!(
                        "AES payload of object {} {} is not a whole number of blocks after its IV",
                        id.0, id.1
                    )));
                }
                let key = if method == Method::Aes128 {
                    self.object_key(id, true)
                } else {
                    self.key.clone()
                };
                cbc_decrypt_padded(&key, &data[..16], &data[16..]).ok_or_else(|| {
                    Error::Pdf(format!(
                        "AES padding is not valid for object {} {}",
                        id.0, id.1
                    ))
                })
            }
        }
    }

    pub fn decrypt_string(&self, id: ObjectId, data: &[u8]) -> Result<Vec<u8>> {
        self.decrypt(id, data, self.string_method)
    }

    pub fn decrypt_stream(&self, id: ObjectId, data: &[u8]) -> Result<Vec<u8>> {
        self.decrypt(id, data, self.stream_method)
    }
}

