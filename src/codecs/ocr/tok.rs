


















use std::collections::HashMap;

use crate::codecs::ocr::gguf::Gguf;


pub fn byte_to_char_table() -> [char; 256] {
    let mut t = ['\0'; 256];
    let mut extra = 0u32;
    for b in 0u16..256 {
        let b = b as u8;
        let printable = (33..=126).contains(&b) || (161..=172).contains(&b) || b >= 174;
        t[b as usize] = if printable {
            b as char
        } else {
            char::from_u32(256 + extra).expect("valid codepoint")
        };
        if !printable {
            extra += 1;
        }
    }
    t
}

pub struct Tokenizer {
    
    pub tokens: Vec<String>,
    
    ids: HashMap<String, u32>,
    
    byte_id: [u32; 256],
    
    merges: HashMap<u64, (u32, u32)>,
    
    specials: Vec<(String, u32)>,
    pub pre: String,
    pub eos: Option<u32>,
    pub bos: Option<u32>,
}

fn pair_key(a: u32, b: u32) -> u64 {
    ((a as u64) << 32) | b as u64
}

#[inline]
fn is_ws(c: char) -> bool {
    c.is_whitespace()
}










#[inline]
fn is_letter(c: char) -> bool {
    c.is_alphabetic() && !in_alpha_non_letter(c as u32)
}






static ALPHA_NON_LETTER: &[u32] = &[
    0x345, 0x345, 0x363, 0x36F, 0x5B0, 0x5BD, 0x5BF, 0x5BF, 0x5C1, 0x5C2, 0x5C4, 0x5C5,
    0x5C7, 0x5C7, 0x610, 0x61A, 0x64B, 0x657, 0x659, 0x65F, 0x670, 0x670, 0x6D6, 0x6DC,
    0x6E1, 0x6E4, 0x6E7, 0x6E8, 0x6ED, 0x6ED, 0x711, 0x711, 0x730, 0x73F, 0x7A6, 0x7B0,
    0x816, 0x817, 0x81B, 0x823, 0x825, 0x827, 0x829, 0x82C, 0x8D4, 0x8DF, 0x8E3, 0x8E9,
    0x8F0, 0x903, 0x93A, 0x93B, 0x93E, 0x94C, 0x94E, 0x94F, 0x955, 0x957, 0x962, 0x963,
    0x981, 0x983, 0x9BE, 0x9C4, 0x9C7, 0x9C8, 0x9CB, 0x9CC, 0x9D7, 0x9D7, 0x9E2, 0x9E3,
    0xA01, 0xA03, 0xA3E, 0xA42, 0xA47, 0xA48, 0xA4B, 0xA4C, 0xA51, 0xA51, 0xA70, 0xA71,
    0xA75, 0xA75, 0xA81, 0xA83, 0xABE, 0xAC5, 0xAC7, 0xAC9, 0xACB, 0xACC, 0xAE2, 0xAE3,
    0xAFA, 0xAFC, 0xB01, 0xB03, 0xB3E, 0xB44, 0xB47, 0xB48, 0xB4B, 0xB4C, 0xB56, 0xB57,
    0xB62, 0xB63, 0xB82, 0xB82, 0xBBE, 0xBC2, 0xBC6, 0xBC8, 0xBCA, 0xBCC, 0xBD7, 0xBD7,
    0xC00, 0xC04, 0xC3E, 0xC44, 0xC46, 0xC48, 0xC4A, 0xC4C, 0xC55, 0xC56, 0xC62, 0xC63,
    0xC81, 0xC83, 0xCBE, 0xCC4, 0xCC6, 0xCC8, 0xCCA, 0xCCC, 0xCD5, 0xCD6, 0xCE2, 0xCE3,
    0xD00, 0xD03, 0xD3E, 0xD44, 0xD46, 0xD48, 0xD4A, 0xD4C, 0xD57, 0xD57, 0xD62, 0xD63,
    0xD81, 0xD83, 0xDCF, 0xDD4, 0xDD6, 0xDD6, 0xDD8, 0xDDF, 0xDF2, 0xDF3, 0xE31, 0xE31,
    0xE34, 0xE3A, 0xE4D, 0xE4D, 0xEB1, 0xEB1, 0xEB4, 0xEB9, 0xEBB, 0xEBC, 0xECD, 0xECD,
    0xF71, 0xF83, 0xF8D, 0xF97, 0xF99, 0xFBC, 0x102B, 0x1036, 0x1038, 0x1038, 0x103B, 0x103E,
    0x1056, 0x1059, 0x105E, 0x1060, 0x1062, 0x1064, 0x1067, 0x106D, 0x1071, 0x1074,
    0x1082, 0x108D, 0x108F, 0x108F, 0x109A, 0x109D, 0x16EE, 0x16F0, 0x1712, 0x1713,
    0x1732, 0x1733, 0x1752, 0x1753, 0x1772, 0x1773, 0x17B6, 0x17C8, 0x1885, 0x1886,
    0x18A9, 0x18A9, 0x1920, 0x192B, 0x1930, 0x1938, 0x1A17, 0x1A1B, 0x1A55, 0x1A5E,
    0x1A61, 0x1A74, 0x1ABF, 0x1AC0, 0x1B00, 0x1B04, 0x1B35, 0x1B43, 0x1B80, 0x1B82,
    0x1BA1, 0x1BA9, 0x1BAC, 0x1BAD, 0x1BE7, 0x1BF1, 0x1C24, 0x1C36, 0x1DD3, 0x1DF4,
    0x2160, 0x2182, 0x2185, 0x2188, 0x24B6, 0x24E9, 0x2DE0, 0x2DFF, 0x3007, 0x3007,
    0x3021, 0x3029, 0x3038, 0x303A, 0xA674, 0xA67B, 0xA69E, 0xA69F, 0xA6E6, 0xA6EF,
    0xA802, 0xA802, 0xA80B, 0xA80B, 0xA823, 0xA827, 0xA880, 0xA881, 0xA8B4, 0xA8C3,
    0xA8C5, 0xA8C5, 0xA8FF, 0xA8FF, 0xA926, 0xA92A, 0xA947, 0xA952, 0xA980, 0xA983,
    0xA9B4, 0xA9BF, 0xA9E5, 0xA9E5, 0xAA29, 0xAA36, 0xAA43, 0xAA43, 0xAA4C, 0xAA4D,
    0xAA7B, 0xAA7D, 0xAAB0, 0xAAB0, 0xAAB2, 0xAAB4, 0xAAB7, 0xAAB8, 0xAABE, 0xAABE,
    0xAAEB, 0xAAEF, 0xAAF5, 0xAAF5, 0xABE3, 0xABEA, 0xFB1E, 0xFB1E, 0x10140, 0x10174,
    0x10341, 0x10341, 0x1034A, 0x1034A, 0x10376, 0x1037A, 0x103D1, 0x103D5, 0x10A01, 0x10A03,
    0x10A05, 0x10A06, 0x10A0C, 0x10A0F, 0x10D24, 0x10D27, 0x10EAB, 0x10EAC, 0x11000, 0x11002,
    0x11038, 0x11045, 0x11080, 0x11082, 0x110B0, 0x110B8, 0x11100, 0x11102, 0x11127, 0x11132,
    0x11145, 0x11146, 0x11180, 0x11182, 0x111B3, 0x111BF, 0x111CE, 0x111CF, 0x1122C, 0x11234,
    0x11237, 0x11237, 0x1123E, 0x1123E, 0x112DF, 0x112E8, 0x11300, 0x11303, 0x1133E, 0x11344,
    0x11347, 0x11348, 0x1134B, 0x1134C, 0x11357, 0x11357, 0x11362, 0x11363, 0x11435, 0x11441,
    0x11443, 0x11445, 0x114B0, 0x114C1, 0x115AF, 0x115B5, 0x115B8, 0x115BE, 0x115DC, 0x115DD,
    0x11630, 0x1163E, 0x11640, 0x11640, 0x116AB, 0x116B5, 0x1171D, 0x1172A, 0x1182C, 0x11838,
    0x11930, 0x11935, 0x11937, 0x11938, 0x1193B, 0x1193C, 0x11940, 0x11940, 0x11942, 0x11942,
    0x119D1, 0x119D7, 0x119DA, 0x119DF, 0x119E4, 0x119E4, 0x11A01, 0x11A0A, 0x11A35, 0x11A39,
    0x11A3B, 0x11A3E, 0x11A51, 0x11A5B, 0x11A8A, 0x11A97, 0x11C2F, 0x11C36, 0x11C38, 0x11C3E,
    0x11C92, 0x11CA7, 0x11CA9, 0x11CB6, 0x11D31, 0x11D36, 0x11D3A, 0x11D3A, 0x11D3C, 0x11D3D,
    0x11D3F, 0x11D41, 0x11D43, 0x11D43, 0x11D47, 0x11D47, 0x11D8A, 0x11D8E, 0x11D90, 0x11D91,
    0x11D93, 0x11D96, 0x11EF3, 0x11EF6, 0x12400, 0x1246E, 0x16F4F, 0x16F4F, 0x16F51, 0x16F87,
    0x16F8F, 0x16F92, 0x16FF0, 0x16FF1, 0x1BC9E, 0x1BC9E, 0x1E000, 0x1E006, 0x1E008, 0x1E018,
    0x1E01B, 0x1E021, 0x1E023, 0x1E024, 0x1E026, 0x1E02A, 0x1E947, 0x1E947, 0x1F130, 0x1F149,
    0x1F150, 0x1F169, 0x1F170, 0x1F189,
];


#[inline]
fn in_alpha_non_letter(c: u32) -> bool {
    let t = ALPHA_NON_LETTER;
    let mut lo = 0usize;
    let mut hi = t.len() / 2;
    while lo < hi {
        let mid = (lo + hi) / 2;
        let (a, b) = (t[2 * mid], t[2 * mid + 1]);
        if c < a {
            hi = mid;
        } else if c > b {
            lo = mid + 1;
        } else {
            return true;
        }
    }
    false
}
#[inline]
fn is_number(c: char) -> bool {
    c.is_numeric()
}

impl Tokenizer {
    pub fn from_gguf(g: &Gguf) -> Result<Tokenizer, String> {
        let model = g.str_of("tokenizer.ggml.model").unwrap_or("gpt2");
        if model != "gpt2" {
            return Err(format!("tokenizer model {model:?} not supported (only gpt2 byte-level BPE)"));
        }
        let toks = g.strings_of("tokenizer.ggml.tokens").ok_or("gguf: tokenizer.ggml.tokens missing")?;
        let tokens: Vec<String> = toks.iter().map(|s| s.to_string()).collect();
        let mut ids = HashMap::with_capacity(tokens.len());
        for (i, t) in tokens.iter().enumerate() {
            ids.insert(t.clone(), i as u32);
        }

        let table = byte_to_char_table();
        let mut byte_id = [u32::MAX; 256];
        for b in 0..256usize {
            let s = table[b].to_string();
            match ids.get(&s) {
                Some(&id) => byte_id[b] = id,
                None => return Err(format!("tokenizer: no vocab entry for byte {b} ({s:?})")),
            }
        }

        let merges_raw = g.strings_of("tokenizer.ggml.merges").ok_or("gguf: tokenizer.ggml.merges missing")?;
        let mut merges = HashMap::with_capacity(merges_raw.len());
        for (rank, m) in merges_raw.iter().enumerate() {
            
            
            let mut it = m.splitn(2, ' ');
            let l = it.next().unwrap_or("");
            let r = it.next().unwrap_or("");
            if r.is_empty() {
                return Err(format!("tokenizer: merge {rank} is malformed: {m:?}"));
            }
            let (li, ri) = match (ids.get(l), ids.get(r)) {
                (Some(&a), Some(&b)) => (a, b),
                _ => return Err(format!("tokenizer: merge {rank} references a token not in the vocab: {m:?}")),
            };
            let joined = format!("{l}{r}");
            let mi = match ids.get(&joined) {
                Some(&i) => i,
                None => return Err(format!("tokenizer: merged token {joined:?} not in the vocab")),
            };
            merges.insert(pair_key(li, ri), (rank as u32, mi));
        }

        
        let mut specials: Vec<(String, u32)> = Vec::new();
        if let Some(types) = g.u32s_of("tokenizer.ggml.token_type") {
            for (i, &t) in types.iter().enumerate() {
                if (t == 3 || t == 4) && i < tokens.len() {
                    specials.push((tokens[i].clone(), i as u32));
                }
            }
        }
        specials.sort_by(|a, b| b.0.len().cmp(&a.0.len()));

        let pre = g.str_of("tokenizer.ggml.pre").unwrap_or("").to_string();
        let eos = g.u32_of("tokenizer.ggml.eos_token_id");
        let bos = g.u32_of("tokenizer.ggml.bos_token_id");
        Ok(Tokenizer { tokens, ids, byte_id, merges, specials, pre, eos, bos })
    }

    pub fn vocab_len(&self) -> usize {
        self.tokens.len()
    }

    pub fn merge_count(&self) -> usize {
        self.merges.len()
    }

    pub fn id_of(&self, token: &str) -> Option<u32> {
        self.ids.get(token).copied()
    }

    
    pub fn pre_tokenize(&self, text: &str) -> Vec<String> {
        let ch: Vec<char> = text.chars().collect();
        let n = ch.len();
        let mut out = Vec::new();
        let mut i = 0;
        while i < n {
            let end = self.match_at(&ch, i).unwrap_or(i + 1);
            out.push(ch[i..end].iter().collect());
            i = end;
        }
        out
    }

    
    fn match_at(&self, ch: &[char], i: usize) -> Option<usize> {
        let n = ch.len();
        let c = ch[i];

        
        if c == '\'' && i + 1 < n {
            let l = ch[i + 1].to_ascii_lowercase();
            match l {
                's' | 't' | 'm' | 'd' => return Some(i + 2),
                'r' | 'v' => {
                    if i + 2 < n && ch[i + 2].to_ascii_lowercase() == 'e' {
                        return Some(i + 3);
                    }
                }
                'l' => {
                    if i + 2 < n && ch[i + 2].to_ascii_lowercase() == 'l' {
                        return Some(i + 3);
                    }
                }
                _ => {}
            }
        }

        
        {
            let mut j = i;
            if !(c == '\r' || c == '\n' || is_letter(c) || is_number(c)) {
                j += 1;
            }
            if j < n && is_letter(ch[j]) {
                let mut k = j;
                while k < n && is_letter(ch[k]) {
                    k += 1;
                }
                return Some(k);
            }
        }

        
        if is_number(c) {
            return Some(i + 1);
        }

        
        {
            let start = if c == ' ' { i + 1 } else { i };
            if start < n && !is_ws(ch[start]) && !is_letter(ch[start]) && !is_number(ch[start]) {
                let mut k = start;
                while k < n && !is_ws(ch[k]) && !is_letter(ch[k]) && !is_number(ch[k]) {
                    k += 1;
                }
                while k < n && (ch[k] == '\r' || ch[k] == '\n') {
                    k += 1;
                }
                return Some(k);
            }
        }

        
        if is_ws(c) {
            let mut p = i;
            while p < n && is_ws(ch[p]) {
                p += 1;
            }
            let mut last_nl = None;
            for k in (i..p).rev() {
                if ch[k] == '\r' || ch[k] == '\n' {
                    last_nl = Some(k);
                    break;
                }
            }
            if let Some(s) = last_nl {
                let mut e = s;
                while e < p && (ch[e] == '\r' || ch[e] == '\n') {
                    e += 1;
                }
                return Some(e);
            }
        }

        
        if is_ws(c) {
            let mut p = i;
            while p < n && is_ws(ch[p]) {
                p += 1;
            }
            if p == n {
                return Some(p);
            }
            if p - i >= 2 {
                return Some(p - 1);
            }
        }

        
        if is_ws(c) {
            let mut p = i;
            while p < n && is_ws(ch[p]) {
                p += 1;
            }
            return Some(p);
        }

        None
    }

    
    fn bpe_piece(&self, piece: &str, out: &mut Vec<u32>) {
        let mut syms: Vec<u32> = piece.as_bytes().iter().map(|&b| self.byte_id[b as usize]).collect();
        if syms.len() < 2 {
            out.extend_from_slice(&syms);
            return;
        }
        loop {
            let mut best: Option<(u32, u32, u32)> = None; 
            for w in syms.windows(2) {
                if let Some(&(rank, _)) = self.merges.get(&pair_key(w[0], w[1])) {
                    if best.map_or(true, |(br, _, _)| rank < br) {
                        best = Some((rank, w[0], w[1]));
                    }
                }
            }
            let Some((_, la, rb)) = best else { break };
            let merged_id = self.merges[&pair_key(la, rb)].1;
            let mut next = Vec::with_capacity(syms.len());
            let mut k = 0;
            while k < syms.len() {
                if k + 1 < syms.len() && syms[k] == la && syms[k + 1] == rb {
                    next.push(merged_id);
                    k += 2;
                } else {
                    next.push(syms[k]);
                    k += 1;
                }
            }
            syms = next;
        }
        out.extend_from_slice(&syms);
    }

    
    pub fn encode(&self, text: &str) -> Vec<u32> {
        let mut out = Vec::new();
        let mut plain_start = 0usize;
        let mut pos = 0usize;
        let bytes = text.as_bytes();
        while pos < bytes.len() {
            let mut hit: Option<(usize, u32)> = None;
            for (s, id) in &self.specials {
                if bytes[pos..].starts_with(s.as_bytes()) {
                    hit = Some((s.len(), *id));
                    break;
                }
            }
            match hit {
                Some((len, id)) => {
                    if plain_start < pos {
                        self.encode_plain(&text[plain_start..pos], &mut out);
                    }
                    out.push(id);
                    pos += len;
                    plain_start = pos;
                }
                None => {
                    
                    let step = text[pos..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                    pos += step;
                }
            }
        }
        if plain_start < bytes.len() {
            self.encode_plain(&text[plain_start..], &mut out);
        }
        out
    }

    fn encode_plain(&self, text: &str, out: &mut Vec<u32>) {
        for piece in self.pre_tokenize(text) {
            self.bpe_piece(&piece, out);
        }
    }

    
    
    pub fn decode(&self, ids: &[u32]) -> String {
        let table = byte_to_char_table();
        let mut inv: HashMap<char, u8> = HashMap::with_capacity(256);
        for b in 0..256usize {
            inv.insert(table[b], b as u8);
        }
        let mut bytes = Vec::new();
        for &id in ids {
            let t = match self.tokens.get(id as usize) {
                Some(t) => t,
                None => continue,
            };
            for c in t.chars() {
                match inv.get(&c) {
                    Some(&b) => bytes.push(b),
                    
                    
                    None => bytes.extend_from_slice(c.to_string().as_bytes()),
                }
            }
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }

    
    pub fn decode_into(&self, id: u32, out: &mut Vec<u8>) {
        let table = byte_to_char_table();
        let mut inv: HashMap<char, u8> = HashMap::with_capacity(256);
        for b in 0..256usize {
            inv.insert(table[b], b as u8);
        }
        if let Some(t) = self.tokens.get(id as usize) {
            for c in t.chars() {
                match inv.get(&c) {
                    Some(&b) => out.push(b),
                    None => out.extend_from_slice(c.to_string().as_bytes()),
                }
            }
        }
    }
}

