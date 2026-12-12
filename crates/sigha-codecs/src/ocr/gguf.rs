use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};

pub const GGML_TYPE_F32: u32 = 0;
pub const GGML_TYPE_F16: u32 = 1;
pub const GGML_TYPE_Q4_0: u32 = 2;
pub const GGML_TYPE_Q8_0: u32 = 8;
pub const GGML_TYPE_Q4_K: u32 = 12;
pub const GGML_TYPE_Q6_K: u32 = 14;

pub fn type_layout(ty: u32) -> Option<(usize, usize)> {
    match ty {
        GGML_TYPE_F32 => Some((4, 1)),
        GGML_TYPE_F16 => Some((2, 1)),
        GGML_TYPE_Q4_0 => Some((18, 32)), 
        GGML_TYPE_Q8_0 => Some((34, 32)), 
        GGML_TYPE_Q4_K => Some((144, 256)), 
        GGML_TYPE_Q6_K => Some((210, 256)), 
        _ => None,
    }
}

pub fn type_name(ty: u32) -> &'static str {
    match ty {
        GGML_TYPE_F32 => "F32",
        GGML_TYPE_F16 => "F16",
        GGML_TYPE_Q4_0 => "Q4_0",
        GGML_TYPE_Q8_0 => "Q8_0",
        GGML_TYPE_Q4_K => "Q4_K",
        GGML_TYPE_Q6_K => "Q6_K",
        _ => "other",
    }
}

#[derive(Debug, Clone)]
pub enum Val {
    U8(u8),
    I8(i8),
    U16(u16),
    I16(i16),
    U32(u32),
    I32(i32),
    F32(f32),
    Bool(bool),
    Str(String),
    Arr(Vec<Val>),
    U64(u64),
    I64(i64),
    F64(f64),
}

impl Val {
    pub fn as_u32(&self) -> Option<u32> {
        match *self {
            Val::U8(v) => Some(v as u32),
            Val::U16(v) => Some(v as u32),
            Val::U32(v) => Some(v),
            Val::I32(v) => Some(v as u32),
            Val::U64(v) => Some(v as u32),
            Val::I64(v) => Some(v as u32),
            _ => { sigha_base::law!(catchall); None },
        }
    }
    pub fn as_f32(&self) -> Option<f32> {
        match *self {
            Val::F32(v) => Some(v),
            Val::F64(v) => Some(v as f32),
            Val::U32(v) => Some(v as f32),
            Val::I32(v) => Some(v as f32),
            _ => { sigha_base::law!(catchall); None },
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Val::Str(s) => Some(s.as_str()),
            _ => { sigha_base::law!(catchall); None },
        }
    }
    pub fn as_arr(&self) -> Option<&[Val]> {
        match self {
            Val::Arr(a) => Some(a.as_slice()),
            _ => { sigha_base::law!(catchall); None },
        }
    }
}

#[derive(Debug, Clone)]
pub struct TensorInfo {
    pub name: String,
    
    pub dims: Vec<u64>,
    pub ty: u32,
    pub offset: u64,
    
    nbytes: u64,
}

impl TensorInfo {
    pub fn cols(&self) -> usize {
        self.dims.first().copied().unwrap_or(1) as usize
    }
    
    pub fn rows(&self) -> usize {
        self.dims.iter().skip(1).map(|&d| d as usize).product::<usize>().max(1)
    }
    pub fn elems(&self) -> usize {
        self.dims.iter().map(|&d| d as usize).product()
    }
    
    pub fn nbytes(&self) -> usize {
        self.nbytes as usize
    }

    fn nbytes_checked(&self) -> Result<u64, String> {
        let (bs, be) = type_layout(self.ty)
            .ok_or_else(|| format!("gguf: tensor {} has unsupported ggml type {}", self.name, self.ty))?;
        let mut elems: u64 = 1;
        for &d in &self.dims {
            elems = elems
                .checked_mul(d)
                .ok_or_else(|| format!("gguf: tensor {} dimensions overflow a u64", self.name))?;
        }
        if be == 0 || !elems.is_multiple_of(be as u64) {
            return Err(format!(
                "gguf: tensor {} has {elems} elements, not a multiple of its block size {be}",
                self.name
            ));
        }
        Ok(elems / be as u64 * bs as u64)
    }
}

pub struct Gguf {
    file: File,
    data_start: u64,
    pub meta: HashMap<String, Val>,
    pub tensors: Vec<TensorInfo>,
    index: HashMap<String, usize>,
}

struct Rd {
    r: BufReader<File>,
    
    len: u64,
}

impl Rd {
    fn remaining(&mut self) -> u64 {
        let pos = self.r.stream_position().unwrap_or(self.len);
        self.len.saturating_sub(pos)
    }

    fn bytes(&mut self, n: usize) -> Result<Vec<u8>, String> {
        let left = self.remaining();
        if n as u64 > left {
            return Err(format!("gguf: truncated file: wanted {n} bytes, {left} left"));
        }
        let mut v = vec![0u8; n];
        self.r
            .read_exact(&mut v)
            .map_err(|e| format!("gguf: read of {n} bytes failed: {e}"))?;
        Ok(v)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.bytes(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        let b = self.bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32, String> {
        let b = self.bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u64(&mut self) -> Result<u64, String> {
        let b = self.bytes(8)?;
        Ok(u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }
    fn i8(&mut self) -> Result<i8, String> {
        Ok(self.u8()? as i8)
    }
    fn i16(&mut self) -> Result<i16, String> {
        Ok(self.u16()? as i16)
    }
    fn i32(&mut self) -> Result<i32, String> {
        Ok(self.u32()? as i32)
    }
    fn i64(&mut self) -> Result<i64, String> {
        Ok(self.u64()? as i64)
    }
    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_bits(self.u32()?))
    }
    fn f64(&mut self) -> Result<f64, String> {
        Ok(f64::from_bits(self.u64()?))
    }
    fn string(&mut self) -> Result<String, String> {
        let n = self.u64()?;
        let left = self.remaining();
        if n > left {
            return Err(format!("gguf: string length {n} exceeds the {left} bytes left in the file"));
        }
        let b = self.bytes(n as usize)?;
        Ok(String::from_utf8(b).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
    }
    fn val(&mut self, ty: u32, depth: usize) -> Result<Val, String> {
        Ok(match ty {
            0 => Val::U8(self.u8()?),
            1 => Val::I8(self.i8()?),
            2 => Val::U16(self.u16()?),
            3 => Val::I16(self.i16()?),
            4 => Val::U32(self.u32()?),
            5 => Val::I32(self.i32()?),
            6 => Val::F32(self.f32()?),
            7 => Val::Bool(self.u8()? != 0),
            8 => Val::Str(self.string()?),
            9 => {
                if depth >= 2 {
                    return Err("gguf: metadata array nested too deep".to_string());
                }
                let et = self.u32()?;
                let n = self.u64()?;
                
                let left = self.remaining();
                if n > left {
                    return Err(format!("gguf: array of {n} values exceeds the {left} bytes left"));
                }
                
                let mut a = Vec::with_capacity((n as usize).min(1 << 20));
                for _ in 0..n {
                    a.push(self.val(et, depth + 1)?);
                }
                Val::Arr(a)
            }
            10 => Val::U64(self.u64()?),
            11 => Val::I64(self.i64()?),
            12 => Val::F64(self.f64()?),
            other => return Err(format!("gguf: unknown metadata value type {other}")),
        })
    }
}

fn align_up(x: u64, a: u64) -> u64 {
    if a <= 1 {
        x
    } else {
        x.div_ceil(a) * a
    }
}

impl Gguf {
    pub fn open(path: &str) -> Result<Gguf, String> {
        let f = File::open(path).map_err(|e| format!("cannot open {path}: {e}"))?;
        let len = f.metadata().map_err(|e| format!("{path}: cannot stat the file: {e}"))?.len();
        let mut r = Rd { r: BufReader::with_capacity(1 << 20, f), len };

        let magic = r.bytes(4)?;
        if magic != b"GGUF" {
            return Err(format!("{path}: not a GGUF file (magic {:?})", magic));
        }
        let version = r.u32()?;
        if version != 2 && version != 3 {
            return Err(format!("{path}: GGUF version {version} not supported (2 or 3)"));
        }
        let n_tensors = r.u64()?;
        let n_kv = r.u64()?;
        
        for (what, n) in [("tensors", n_tensors), ("metadata entries", n_kv)] {
            if n > len {
                return Err(format!("{path}: header claims {n} {what} in a {len}-byte file"));
            }
            if n > 4_000_000 {
                return Err(format!("{path}: header claims {n} {what}, refusing"));
            }
        }

        let mut meta = HashMap::with_capacity(n_kv as usize);
        for _ in 0..n_kv {
            let key = r.string()?;
            let ty = r.u32()?;
            let v = r.val(ty, 0)?;
            meta.insert(key, v);
        }

        let mut tensors: Vec<TensorInfo> = Vec::with_capacity(n_tensors as usize);
        for _ in 0..n_tensors {
            let name = r.string()?;
            let nd = r.u32()? as usize;
            if nd == 0 || nd > 8 {
                return Err(format!("{path}: tensor {name} declares {nd} dimensions"));
            }
            let mut dims = Vec::with_capacity(nd);
            for _ in 0..nd {
                dims.push(r.u64()?);
            }
            let ty = r.u32()?;
            let offset = r.u64()?;
            tensors.push(TensorInfo { name, dims, ty, offset, nbytes: 0 });
        }

        let alignment = meta
            .get("general.alignment")
            .and_then(|v| v.as_u32())
            .map(|v| v as u64)
            .unwrap_or(32);
        let header_end = r.r.stream_position().map_err(|e| e.to_string())?;
        let data_start = align_up(header_end, alignment);
        let file = r.r.into_inner();

        for t in tensors.iter_mut() {
            let n = t.nbytes_checked()?;
            let end = data_start
                .checked_add(t.offset)
                .and_then(|v| v.checked_add(n))
                .ok_or_else(|| format!("{path}: tensor {} offset {} overflows", t.name, t.offset))?;
            if end > len {
                return Err(format!(
                    "{path}: tensor {} ends at byte {end} of a {len}-byte file (truncated or corrupt)",
                    t.name
                ));
            }
            t.nbytes = n;
        }

        let mut index = HashMap::with_capacity(tensors.len());
        for (i, t) in tensors.iter().enumerate() {
            index.insert(t.name.clone(), i);
        }
        Ok(Gguf { file, data_start, meta, tensors, index })
    }

    fn file_len(&self) -> u64 {
        self.file.metadata().map(|m| m.len()).unwrap_or(u64::MAX)
    }

    pub fn tensor(&self, name: &str) -> Option<&TensorInfo> {
        self.index.get(name).map(|&i| &self.tensors[i])
    }

    pub fn read_raw(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let info = self
            .tensor(name)
            .ok_or_else(|| format!("gguf: tensor {name} missing"))?
            .clone();
        let n = info.nbytes();
        let at = self.data_start + info.offset;
        
        if at.checked_add(n as u64).is_none_or(|end| end > self.file_len()) {
            return Err(format!("gguf: tensor {name} runs past the end of the file"));
        }
        self.file
            .seek(SeekFrom::Start(at))
            .map_err(|e| format!("gguf: seek to {at} failed: {e}"))?;
        let mut buf = vec![0u8; n];
        self.file
            .read_exact(&mut buf)
            .map_err(|e| format!("gguf: read of {n} bytes for {name} failed: {e}"))?;
        Ok(buf)
    }

    pub fn has(&self, name: &str) -> bool {
        self.index.contains_key(name)
    }

    pub fn u32_of(&self, key: &str) -> Option<u32> {
        self.meta.get(key).and_then(|v| v.as_u32())
    }
    pub fn f32_of(&self, key: &str) -> Option<f32> {
        self.meta.get(key).and_then(|v| v.as_f32())
    }
    pub fn str_of(&self, key: &str) -> Option<&str> {
        self.meta.get(key).and_then(|v| v.as_str())
    }
    pub fn arr_of(&self, key: &str) -> Option<&[Val]> {
        self.meta.get(key).and_then(|v| v.as_arr())
    }
    pub fn strings_of(&self, key: &str) -> Option<Vec<&str>> {
        let a = self.arr_of(key)?;
        let mut out = Vec::with_capacity(a.len());
        for v in a {
            out.push(v.as_str()?);
        }
        Some(out)
    }
    pub fn u32s_of(&self, key: &str) -> Option<Vec<u32>> {
        let a = self.arr_of(key)?;
        let mut out = Vec::with_capacity(a.len());
        for v in a {
            out.push(v.as_u32()?);
        }
        Some(out)
    }
}
