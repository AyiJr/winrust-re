//! CRC-32, deflate (LZ77 with lazy matching, dynamic Huffman blocks) and the tables inflate shares with it.

// ---------- CRC-32 ----------

pub(super) const fn crc_tables() -> [[u32; 256]; 8] {
    let mut t = [[0u32; 256]; 8];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[0][i] = c;
        i += 1;
    }
    let mut i = 0;
    while i < 256 {
        let mut s = 1;
        while s < 8 {
            t[s][i] = (t[s - 1][i] >> 8) ^ t[0][(t[s - 1][i] & 0xFF) as usize];
            s += 1;
        }
        i += 1;
    }
    t
}
pub(super) static CRC: [[u32; 256]; 8] = crc_tables();

/// CRC-32 of `data` continuing `crc` (start with 0).
pub fn crc32(crc: u32, data: &[u8]) -> u32 {
    let mut c = !crc;
    let mut ch = data.chunks_exact(8);
    for b in &mut ch {
        let lo = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) ^ c;
        let hi = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        c = CRC[7][(lo & 0xFF) as usize]
            ^ CRC[6][((lo >> 8) & 0xFF) as usize]
            ^ CRC[5][((lo >> 16) & 0xFF) as usize]
            ^ CRC[4][(lo >> 24) as usize]
            ^ CRC[3][(hi & 0xFF) as usize]
            ^ CRC[2][((hi >> 8) & 0xFF) as usize]
            ^ CRC[1][((hi >> 16) & 0xFF) as usize]
            ^ CRC[0][(hi >> 24) as usize];
    }
    for &b in ch.remainder() {
        c = CRC[0][((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

// ---------- shared deflate tables ----------

pub(super) const LBASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
pub(super) const LEXT: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
pub(super) const DBASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
pub(super) const DEXT: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
pub(super) const CL_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

pub(super) const fn len_codes() -> [u8; 259] {
    let mut t = [0u8; 259];
    let mut c = 0;
    while c < 29 {
        let mut l = LBASE[c] as usize;
        let end = if c == 28 { 259 } else { LBASE[c + 1] as usize };
        while l < end {
            t[l] = c as u8;
            l += 1;
        }
        c += 1;
    }
    t[258] = 28;
    t
}
pub(super) static LEN_CODE: [u8; 259] = len_codes();

pub(super) fn dist_code(d: usize) -> usize {
    let x = d - 1;
    if x < 4 {
        x
    } else {
        let l = (usize::BITS - 1 - x.leading_zeros()) as usize;
        2 * l + ((x >> (l - 1)) & 1)
    }
}

pub(super) fn rev_bits(mut c: u32, n: u32) -> u32 {
    let mut r = 0;
    for _ in 0..n {
        r = (r << 1) | (c & 1);
        c >>= 1;
    }
    r
}

// ---------- deflate ----------

/// Code lengths (at most `limit`) of a canonical Huffman code for these frequencies; the code is complete.
pub(super) fn code_lengths(freq: &[u32], limit: u32) -> Vec<u8> {
    let mut len = vec![0u8; freq.len()];
    let used: Vec<usize> = (0..freq.len()).filter(|&i| freq[i] > 0).collect();
    match used.len() {
        0 => return len,
        1 => {
            len[used[0]] = 1;
            return len;
        }
        _ => {}
    }
    // Huffman tree by a heap; the depth of a leaf is its length
    let mut parent = vec![usize::MAX; freq.len() + used.len()];
    let mut heap = std::collections::BinaryHeap::new();
    for &i in &used {
        heap.push(std::cmp::Reverse((freq[i] as u64, i)));
    }
    let mut next = freq.len();
    while heap.len() > 1 {
        let std::cmp::Reverse((fa, a)) = heap.pop().unwrap();
        let std::cmp::Reverse((fb, b)) = heap.pop().unwrap();
        parent[a] = next;
        parent[b] = next;
        heap.push(std::cmp::Reverse((fa + fb, next)));
        next += 1;
    }
    for &i in &used {
        let (mut d, mut n) = (0u32, i);
        while parent[n] != usize::MAX {
            n = parent[n];
            d += 1;
        }
        len[i] = d.min(limit) as u8;
    }
    // the clamp can oversubscribe the code: lengthen the cheapest codes until it fits, then spend the slack on the commonest
    let unit = |l: u8| 1u64 << (limit - l as u32);
    let mut kraft: u64 = used.iter().map(|&i| unit(len[i])).sum();
    let full = 1u64 << limit;
    let mut by_freq = used.clone();
    by_freq.sort_by_key(|&i| std::cmp::Reverse(freq[i]));
    while kraft > full {
        let i = *used.iter().filter(|&&i| (len[i] as u32) < limit).max_by_key(|&&i| (len[i], std::cmp::Reverse(freq[i]))).unwrap();
        kraft -= unit(len[i]) / 2; // len -> len + 1 halves its share
        len[i] += 1;
    }
    loop {
        let mut changed = false;
        for &i in &by_freq {
            if kraft < full && len[i] > 1 && full - kraft >= unit(len[i]) {
                kraft += unit(len[i]); // len -> len - 1 doubles its share: adds one more of the same
                len[i] -= 1;
                changed = true;
            }
        }
        if kraft == full || !changed {
            break;
        }
    }
    len
}

/// Canonical codes for the lengths, already bit-reversed for the LSB-first stream.
pub(super) fn codes(len: &[u8]) -> Vec<u32> {
    let mut count = [0u32; 16];
    for &l in len {
        count[l as usize] += 1;
    }
    count[0] = 0;
    let (mut next, mut code) = ([0u32; 16], 0u32);
    for b in 1..16 {
        code = (code + count[b - 1]) << 1;
        next[b] = code;
    }
    len.iter()
        .map(|&l| {
            if l == 0 {
                return 0;
            }
            let c = next[l as usize];
            next[l as usize] += 1;
            rev_bits(c, l as u32)
        })
        .collect()
}

pub(super) struct BitW {
    acc: u64,
    n: u32,
}

impl BitW {
    fn put(&mut self, out: &mut Vec<u8>, v: u32, bits: u32) {
        self.acc |= (v as u64) << self.n;
        self.n += bits;
        while self.n >= 8 {
            out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }
    fn align(&mut self, out: &mut Vec<u8>) {
        if self.n > 0 {
            out.push(self.acc as u8);
            self.acc = 0;
            self.n = 0;
        }
    }
}

pub(super) const WIN: usize = 32768;
pub(super) const HASH_BITS: u32 = 15;
pub(super) const MAX_CHAIN: u32 = 16;
pub(super) const LAZY_BELOW: u32 = 16;

/// Deflate with a bit stream that continues across chunks; a match may reach back into the last 32 KB of the previous chunk.
pub struct Deflater {
    bw: BitW,
    head: Vec<u32>,
    prev: Vec<u32>,
    next_ins: usize,
    hist: Vec<u8>,
}

/// Bytes that look random (an already compressed file): not worth a match search. Order-0 entropy of 8 samples of 512 bytes.
pub(super) fn looks_random(d: &[u8]) -> bool {
    if d.len() < 4096 {
        return false;
    }
    let mut count = [0u32; 256];
    let step = d.len() / 8;
    for k in 0..8 {
        for &b in &d[k * step..k * step + 512] {
            count[b as usize] += 1;
        }
    }
    let h: f64 = count.iter().filter(|&&c| c > 0).map(|&c| { let p = c as f64 / 4096.0; -p * p.log2() }).sum();
    h > 7.8
}

impl Deflater {
    pub fn new() -> Self {
        Deflater { bw: BitW { acc: 0, n: 0 }, head: vec![u32::MAX; 1 << HASH_BITS], prev: vec![u32::MAX; WIN], next_ins: 0, hist: Vec::new() }
    }

    fn hash(d: &[u8], i: usize) -> usize {
        let v = u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]);
        (v.wrapping_mul(0x9E37_79B1) >> (32 - HASH_BITS)) as usize
    }

    fn ins(&mut self, d: &[u8], i: usize) {
        if i >= self.next_ins && i + 4 <= d.len() {
            let h = Self::hash(d, i);
            self.prev[i & (WIN - 1)] = self.head[h];
            self.head[h] = i as u32;
            self.next_ins = i + 1;
        }
    }

    fn search(&self, d: &[u8], i: usize) -> (u32, u32) {
        if i + 4 > d.len() {
            return (0, 0);
        }
        let max = (d.len() - i).min(258);
        let (mut best, mut best_d) = (0usize, 0usize);
        let mut cand = self.head[Self::hash(d, i)];
        let mut chain = MAX_CHAIN;
        while cand != u32::MAX && chain > 0 {
            let c = cand as usize;
            if c >= i || i - c > WIN {
                break;
            }
            let mut l = 0;
            while l + 8 <= max {
                let x = u64::from_le_bytes(d[c + l..c + l + 8].try_into().unwrap()) ^ u64::from_le_bytes(d[i + l..i + l + 8].try_into().unwrap());
                if x != 0 {
                    l += (x.trailing_zeros() / 8) as usize;
                    break;
                }
                l += 8;
            }
            while l < max && d[c + l] == d[i + l] {
                l += 1;
            }
            if l > best {
                best = l;
                best_d = i - c;
                if l == max {
                    break;
                }
                if l >= 128 {
                    chain >>= 2;
                }
            }
            let nxt = self.prev[c & (WIN - 1)];
            if nxt >= cand {
                break;
            }
            cand = nxt;
            chain -= 1;
        }
        if best < 4 && !(best == 3 && best_d <= 4096) { (0, 0) } else { (best as u32, best_d as u32) }
    }

    /// Appends the compressed form of `data` (not the end of the stream: call `finish` after the last chunk).
    pub fn chunk(&mut self, data: &[u8], out: &mut Vec<u8>) {
        if data.is_empty() {
            return;
        }
        if looks_random(data) {
            self.stored(data, out);
        } else {
            self.matched(data, out);
        }
        self.hist.extend_from_slice(data);
        if self.hist.len() > WIN {
            self.hist.drain(..self.hist.len() - WIN);
        }
    }

    fn matched(&mut self, data: &[u8], out: &mut Vec<u8>) {
        let h = self.hist.len();
        let mut buf = Vec::with_capacity(h + data.len());
        buf.extend_from_slice(&self.hist);
        buf.extend_from_slice(data);
        let d = &buf[..];
        self.head.fill(u32::MAX);
        self.next_ins = 0;
        for j in 0..h {
            self.ins(d, j);
        }
        let mut syms: Vec<u32> = Vec::with_capacity(data.len() / 2 + 16); // literal = byte, match = len << 16 | dist
        let n = d.len();
        let mut i = h;
        while i < n {
            let mut m = self.search(d, i);
            self.ins(d, i);
            if m.0 >= 3 {
                while m.0 < LAZY_BELOW && i + 1 < n {
                    let m2 = self.search(d, i + 1);
                    if m2.0 <= m.0 {
                        break;
                    }
                    syms.push(d[i] as u32);
                    i += 1;
                    self.ins(d, i);
                    m = m2;
                }
                syms.push(m.0 << 16 | m.1);
                // inside a long match only its start and end go into the hash: the middle is rarely found again and costs time
                let end = i + m.0 as usize;
                for j in (i + 1..end).filter(|&j| m.0 < 48 || j < i + 17 || j + 16 >= end) {
                    self.ins(d, j);
                }
                i = end;
            } else {
                syms.push(d[i] as u32);
                i += 1;
            }
        }
        self.block(data, &syms, out);
    }

    fn stored(&mut self, raw: &[u8], out: &mut Vec<u8>) {
        for part in raw.chunks(65535) {
            self.bw.put(out, 0, 3);
            self.bw.align(out);
            out.extend_from_slice(&(part.len() as u16).to_le_bytes());
            out.extend_from_slice(&(!(part.len() as u16)).to_le_bytes());
            out.extend_from_slice(part);
        }
    }

    fn block(&mut self, raw: &[u8], syms: &[u32], out: &mut Vec<u8>) {
        let (mut lf, mut df) = ([0u32; 286], [0u32; 30]);
        lf[256] = 1;
        for &s in syms {
            if s >> 16 == 0 {
                lf[s as usize] += 1;
            } else {
                lf[257 + LEN_CODE[(s >> 16) as usize] as usize] += 1;
                df[dist_code((s & 0xFFFF) as usize)] += 1;
            }
        }
        if df.iter().all(|&f| f == 0) {
            df[0] = 1;
        }
        let ll = code_lengths(&lf, 15);
        let dl = code_lengths(&df, 15);
        let hlit = (257..=286).rev().find(|&n| ll[n - 1] != 0).unwrap_or(257);
        let hdist = (1..=30).rev().find(|&n| dl[n - 1] != 0).unwrap_or(1);
        // the lengths as run-length symbols (16 = repeat previous, 17 / 18 = zeros)
        let all: Vec<u8> = ll[..hlit].iter().chain(&dl[..hdist]).copied().collect();
        let mut rl: Vec<(u8, u8)> = vec![];
        let mut k = 0;
        while k < all.len() {
            let v = all[k];
            let mut run = 1;
            while k + run < all.len() && all[k + run] == v {
                run += 1;
            }
            k += run;
            if v == 0 {
                while run >= 3 {
                    let r = run.min(138);
                    if r >= 11 { rl.push((18, (r - 11) as u8)) } else { rl.push((17, (r - 3) as u8)) }
                    run -= r;
                }
            } else {
                rl.push((v, 0));
                run -= 1;
                while run >= 3 {
                    let r = run.min(6);
                    rl.push((16, (r - 3) as u8));
                    run -= r;
                }
            }
            for _ in 0..run {
                rl.push((v, 0));
            }
        }
        let mut cf = [0u32; 19];
        for &(s, _) in &rl {
            cf[s as usize] += 1;
        }
        let cl = code_lengths(&cf, 7);
        let hclen = (4..=19).rev().find(|&n| cl[CL_ORDER[n - 1]] != 0).unwrap_or(4);
        // dynamic against stored, in bits
        let mut bits: u64 = 17 + 3 * hclen as u64;
        bits += rl.iter().map(|&(s, _)| cl[s as usize] as u64 + [0, 0, 0, 2, 3, 7][if s >= 16 { s as usize - 13 } else { 0 }]).sum::<u64>();
        bits += (0..286).map(|i| lf[i] as u64 * (ll[i] as u64 + if i >= 257 { LEXT[i - 257] as u64 } else { 0 })).sum::<u64>();
        bits += (0..30).map(|i| df[i] as u64 * (dl[i] as u64 + DEXT[i] as u64)).sum::<u64>();
        let stored_bits = raw.len() as u64 * 8 + 40 * (raw.len() as u64 / 65535 + 1);
        if bits >= stored_bits {
            self.stored(raw, out);
            return;
        }
        let (lc, dc, cc) = (codes(&ll), codes(&dl), codes(&cl));
        let bw = &mut self.bw;
        bw.put(out, 0b100, 3); // not final (0), dynamic Huffman (type 2, LSB first)
        bw.put(out, (hlit - 257) as u32, 5);
        bw.put(out, (hdist - 1) as u32, 5);
        bw.put(out, (hclen - 4) as u32, 4);
        for &o in &CL_ORDER[..hclen] {
            bw.put(out, cl[o] as u32, 3);
        }
        for &(s, x) in &rl {
            bw.put(out, cc[s as usize], cl[s as usize] as u32);
            match s {
                16 => bw.put(out, x as u32, 2),
                17 => bw.put(out, x as u32, 3),
                18 => bw.put(out, x as u32, 7),
                _ => {}
            }
        }
        for &s in syms {
            if s >> 16 == 0 {
                bw.put(out, lc[s as usize], ll[s as usize] as u32);
            } else {
                let (len, dist) = ((s >> 16) as usize, (s & 0xFFFF) as usize);
                let c = LEN_CODE[len] as usize;
                bw.put(out, lc[257 + c], ll[257 + c] as u32);
                bw.put(out, (len - LBASE[c] as usize) as u32, LEXT[c] as u32);
                let d = dist_code(dist);
                bw.put(out, dc[d], dl[d] as u32);
                bw.put(out, (dist - DBASE[d] as usize) as u32, DEXT[d] as u32);
            }
        }
        bw.put(out, lc[256], ll[256] as u32);
    }

    /// Ends the stream: an empty final block, padded to a whole byte.
    pub fn finish(&mut self, out: &mut Vec<u8>) {
        self.bw.put(out, 0b011, 3); // final, fixed Huffman
        self.bw.put(out, 0, 7); // end of block
        self.bw.align(out);
    }
}

/// The whole of `data` as one deflate stream.
pub fn deflate(data: &[u8]) -> Vec<u8> {
    let mut d = Deflater::new();
    let mut out = Vec::with_capacity(data.len() / 2 + 64);
    for c in data.chunks(CHUNK) {
        d.chunk(c, &mut out);
    }
    d.finish(&mut out);
    out
}

pub const CHUNK: usize = 1 << 20;
pub(super) const FLUSH_AT: usize = (1 << 19) + WIN;
