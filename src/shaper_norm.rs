










use crate::shaping_data::{CCC_RANGES, COMPOSE, DECOMP};


pub fn ccc(c: char) -> u8 {
    let c = c as u32;
    CCC_RANGES
        .binary_search_by(|(a, b, _)| {
            if *b < c {
                std::cmp::Ordering::Less
            } else if *a > c {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .map(|i| CCC_RANGES[i].2)
        .unwrap_or(0)
}


const S_BASE: u32 = 0xAC00;
const L_BASE: u32 = 0x1100;
const V_BASE: u32 = 0x1161;
const T_BASE: u32 = 0x11A7;
const L_COUNT: u32 = 19;
const V_COUNT: u32 = 21;
const T_COUNT: u32 = 28;
const N_COUNT: u32 = V_COUNT * T_COUNT;
const S_COUNT: u32 = L_COUNT * N_COUNT;

fn decompose_char(c: char, out: &mut Vec<char>) {
    let u = c as u32;
    if (S_BASE..S_BASE + S_COUNT).contains(&u) {
        let s = u - S_BASE;
        out.push(char::from_u32(L_BASE + s / N_COUNT).unwrap());
        out.push(char::from_u32(V_BASE + (s % N_COUNT) / T_COUNT).unwrap());
        if s % T_COUNT != 0 {
            out.push(char::from_u32(T_BASE + s % T_COUNT).unwrap());
        }
        return;
    }
    if let Ok(i) = DECOMP.binary_search_by(|(cp, _)| cp.cmp(&u)) {
        let [a, b] = DECOMP[i].1;
        
        decompose_char(char::from_u32(a).unwrap(), out);
        if b != 0 {
            decompose_char(char::from_u32(b).unwrap(), out);
        }
        return;
    }
    out.push(c);
}



fn canonical_order(v: &mut [(char, u8)]) {
    for i in 1..v.len() {
        let mut j = i;
        while j > 0 && v[j - 1].1 > v[j].1 && v[j].1 != 0 {
            v.swap(j - 1, j);
            j -= 1;
        }
    }
}


pub fn nfd(s: &str) -> String {
    let mut raw: Vec<char> = Vec::with_capacity(s.len());
    for c in s.chars() {
        decompose_char(c, &mut raw);
    }
    let mut v: Vec<(char, u8)> = raw.iter().map(|&c| (c, ccc(c))).collect();
    canonical_order(&mut v);
    v.iter().map(|(c, _)| c).collect()
}

fn compose_pair(starter: char, c: char) -> Option<char> {
    let (a, b) = (starter as u32, c as u32);
    
    if (L_BASE..L_BASE + L_COUNT).contains(&a) && (V_BASE..V_BASE + V_COUNT).contains(&b) {
        return char::from_u32(S_BASE + (a - L_BASE) * N_COUNT + (b - V_BASE) * T_COUNT);
    }
    if (S_BASE..S_BASE + S_COUNT).contains(&a)
        && (a - S_BASE) % T_COUNT == 0
        && (T_BASE + 1..T_BASE + T_COUNT).contains(&b)
    {
        return char::from_u32(a + (b - T_BASE));
    }
    COMPOSE
        .binary_search_by(|(x, y, _)| (*x, *y).cmp(&(a, b)))
        .ok()
        .map(|i| char::from_u32(COMPOSE[i].2).unwrap())
}


pub fn nfc(s: &str) -> String {
    let d = nfd(s);
    let mut out: Vec<char> = Vec::with_capacity(d.len());
    let mut starter: Option<usize> = None;
    let mut last_ccc = 0u8;
    for c in d.chars() {
        let cc = ccc(c);
        if let Some(s) = starter {
            
            
            if (last_ccc == 0 || last_ccc < cc) && compose_pair(out[s], c).is_some() {
                out[s] = compose_pair(out[s], c).unwrap();
                continue;
            }
        }
        if cc == 0 {
            starter = Some(out.len());
        }
        last_ccc = cc;
        out.push(c);
    }
    out.iter().collect()
}

