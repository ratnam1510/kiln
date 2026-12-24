//! A small QR encoder (ISO/IEC 18004, byte mode, level L, versions 1 to 10): enough for a pairing link.


#[derive(Clone, Debug)]
pub struct Qr {
    pub size: usize,
    /// `true` = dark module.
    pub modules: Vec<bool>,
}

// (version, data_codewords, ec_codewords_per_block, blocks_group1, data_per_g1, blocks_group2, data_per_g2)
const QR_SPECS_L: [(usize, usize, usize, usize, usize, usize, usize); 10] = [
    (1, 19, 7, 1, 19, 0, 0),
    (2, 34, 10, 1, 34, 0, 0),
    (3, 55, 15, 1, 55, 0, 0),
    (4, 80, 20, 1, 80, 0, 0),
    (5, 108, 26, 1, 108, 0, 0),
    (6, 136, 18, 2, 68, 0, 0),
    (7, 156, 20, 2, 78, 0, 0),
    (8, 194, 24, 2, 97, 0, 0),
    (9, 232, 30, 2, 116, 0, 0),
    (10, 274, 18, 2, 68, 2, 69),
];

const ALIGN_CENTERS: [&[usize]; 10] = [
    &[],
    &[6, 18],
    &[6, 22],
    &[6, 26],
    &[6, 30],
    &[6, 34],
    &[6, 22, 38],
    &[6, 24, 42],
    &[6, 26, 46],
    &[6, 28, 50],
];

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            p ^= a;
        }
        let hi = a & 0x80;
        a <<= 1;
        if hi != 0 {
            a ^= 0x1D;
        }
        b >>= 1;
    }
    p
}

fn rs_generator(degree: usize) -> Vec<u8> {
    let mut poly = vec![1u8];
    let mut root = 1u8;
    for _ in 0..degree {
        let mut next = vec![0u8; poly.len() + 1];
        for (i, &c) in poly.iter().enumerate() {
            next[i] ^= c;
            next[i + 1] ^= gf_mul(c, root);
        }
        poly = next;
        root = gf_mul(root, 2);
    }
    poly
}

fn rs_remainder(data: &[u8], degree: usize) -> Vec<u8> {
    let poly = rs_generator(degree);
    let mut rem = vec![0u8; degree];
    for &b in data {
        let factor = b ^ rem[0];
        rem.rotate_left(1);
        rem[degree - 1] = 0;
        for i in 0..degree {
            rem[i] ^= gf_mul(poly[i + 1], factor);
        }
    }
    rem
}

fn push_bits(bits: &mut Vec<bool>, val: u32, len: usize) {
    for i in (0..len).rev() {
        bits.push(((val >> i) & 1) != 0);
    }
}

fn bch_format(mask: usize) -> u32 {
    // ECC L = 0b01
    let data = ((0b01u32) << 3) | (mask as u32);
    let mut rem = data << 10;
    for i in (0..5).rev() {
        if ((rem >> (i + 10)) & 1) != 0 {
            rem ^= 0b10100110111 << i;
        }
    }
    ((data << 10) | rem) ^ 0b101010000010010
}

fn bch_version(ver: usize) -> u32 {
    let data = ver as u32;
    let mut rem = data << 12;
    for i in (0..6).rev() {
        if ((rem >> (i + 12)) & 1) != 0 {
            rem ^= 0b1111100100101 << i;
        }
    }
    (data << 12) | rem
}

impl Qr {
    pub fn encode(data: &[u8]) -> Result<Qr, &'static str> {
        let spec = QR_SPECS_L
            .iter()
            .copied()
            .find(|&(ver, data_cw, ..)| {
                let count_bits = if ver <= 9 { 8 } else { 16 };
                let needed_bits = 4 + count_bits + data.len() * 8;
                needed_bits <= data_cw * 8
            })
            .ok_or("URL too long for QR code")?;
        let (ver, data_cw, ec_cw, g1_blocks, g1_len, g2_blocks, g2_len) = spec;

        // Build bit stream: byte mode (0100) + length + bytes + terminator + padding
        let mut bits = Vec::with_capacity(data_cw * 8);
        push_bits(&mut bits, 0b0100, 4);
        push_bits(&mut bits, data.len() as u32, if ver <= 9 { 8 } else { 16 });
        for &b in data {
            push_bits(&mut bits, b as u32, 8);
        }
        let max_bits = data_cw * 8;
        let term = (max_bits - bits.len()).min(4);
        push_bits(&mut bits, 0, term);
        while bits.len() % 8 != 0 {
            bits.push(false);
        }
        let mut codewords = Vec::with_capacity(data_cw);
        for chunk in bits.chunks(8) {
            let mut byte = 0u8;
            for &b in chunk {
                byte = (byte << 1) | (b as u8);
            }
            codewords.push(byte);
        }
        let mut pad_idx = 0;
        while codewords.len() < data_cw {
            codewords.push(if pad_idx % 2 == 0 { 0xEC } else { 0x11 });
            pad_idx += 1;
        }

        // Split into blocks & compute Reed-Solomon EC codewords
        let mut data_blocks = Vec::new();
        let mut ec_blocks = Vec::new();
        let mut off = 0;
        for _ in 0..g1_blocks {
            let blk = &codewords[off..off + g1_len];
            ec_blocks.push(rs_remainder(blk, ec_cw));
            data_blocks.push(blk.to_vec());
            off += g1_len;
        }
        for _ in 0..g2_blocks {
            let blk = &codewords[off..off + g2_len];
            ec_blocks.push(rs_remainder(blk, ec_cw));
            data_blocks.push(blk.to_vec());
            off += g2_len;
        }

        // Interleave data then EC codewords
        let mut final_cw = Vec::with_capacity(data_cw + ec_cw * (g1_blocks + g2_blocks));
        let max_data_len = data_blocks.iter().map(|b| b.len()).max().unwrap_or(0);
        for i in 0..max_data_len {
            for b in &data_blocks {
                if let Some(&v) = b.get(i) {
                    final_cw.push(v);
                }
            }
        }
        for i in 0..ec_cw {
            for b in &ec_blocks {
                final_cw.push(b[i]);
            }
        }

        let size = 17 + 4 * ver;
        let mut base = vec![false; size * size];
        let mut is_fn = vec![false; size * size];
        let set_fn = |m: &mut [bool], f: &mut [bool], x: usize, y: usize, v: bool| {
            m[y * size + x] = v;
            f[y * size + x] = true;
        };

        // Finder patterns + separators
        for &(ox, oy) in &[(0usize, 0usize), (size - 7, 0), (0, size - 7)] {
            for dy in -1isize..=7 {
                for dx in -1isize..=7 {
                    let x = ox as isize + dx;
                    let y = oy as isize + dy;
                    if x < 0 || y < 0 || x >= size as isize || y >= size as isize {
                        continue;
                    }
                    let inside = dx >= 0 && dx <= 6 && dy >= 0 && dy <= 6;
                    let dark = inside && ((dx == 0 || dx == 6 || dy == 0 || dy == 6) || (dx >= 2 && dx <= 4 && dy >= 2 && dy <= 4));
                    set_fn(&mut base, &mut is_fn, x as usize, y as usize, dark);
                }
            }
        }

        // Timing patterns (must run before alignment so overlapping alignment centers are skipped)
        for i in 8..size - 8 {
            let dark = i % 2 == 0;
            if !is_fn[6 * size + i] {
                set_fn(&mut base, &mut is_fn, i, 6, dark);
            }
            if !is_fn[i * size + 6] {
                set_fn(&mut base, &mut is_fn, 6, i, dark);
            }
        }

        // Alignment patterns
        let centers = ALIGN_CENTERS[ver - 1];
        for &cy in centers {
            for &cx in centers {
                if is_fn[cy * size + cx] {
                    continue;
                }
                for dy in -2isize..=2 {
                    for dx in -2isize..=2 {
                        let d = dx.abs().max(dy.abs());
                        let dark = d == 0 || d == 2;
                        set_fn(&mut base, &mut is_fn, (cx as isize + dx) as usize, (cy as isize + dy) as usize, dark);
                    }
                }
            }
        }

        // Dark module + reserve format info areas
        set_fn(&mut base, &mut is_fn, 8, size - 8, true);
        for i in 0..9 {
            if !is_fn[8 * size + i] {
                set_fn(&mut base, &mut is_fn, i, 8, false);
            }
            if !is_fn[i * size + 8] {
                set_fn(&mut base, &mut is_fn, 8, i, false);
            }
        }
        for i in 0..8 {
            set_fn(&mut base, &mut is_fn, size - 1 - i, 8, false);
            set_fn(&mut base, &mut is_fn, 8, size - 1 - i, false);
        }

        // Version info (V7+)
        if ver >= 7 {
            let vbits = bch_version(ver);
            for i in 0..18 {
                let dark = ((vbits >> i) & 1) != 0;
                let a = size - 11 + (i % 3);
                let b = i / 3;
                set_fn(&mut base, &mut is_fn, a, b, dark);
                set_fn(&mut base, &mut is_fn, b, a, dark);
            }
        }

        // Place data bits in zig-zag columns
        let mut bit_idx = 0usize;
        let total_bits = final_cw.len() * 8;
        let mut x = size as isize - 1;
        let mut upward = true;
        while x > 0 {
            if x == 6 {
                x -= 1;
            }
            for step in 0..size {
                let y = if upward { size - 1 - step } else { step };
                for dx in 0..2 {
                    let cx = (x - dx) as usize;
                    if !is_fn[y * size + cx] {
                        let v = if bit_idx < total_bits {
                            let byte = final_cw[bit_idx / 8];
                            ((byte >> (7 - (bit_idx % 8))) & 1) != 0
                        } else {
                            false
                        };
                        base[y * size + cx] = v;
                        bit_idx += 1;
                    }
                }
            }
            x -= 2;
            upward = !upward;
        }

        // Try all 8 masks and pick lowest ISO penalty
        let mut best_modules = base.clone();
        let mut best_penalty = usize::MAX;
        for mask in 0..8 {
            let mut m = base.clone();
            for y in 0..size {
                for x in 0..size {
                    if !is_fn[y * size + x] && mask_bit(mask, x, y) {
                        m[y * size + x] = !m[y * size + x];
                    }
                }
            }
            apply_format(&mut m, size, bch_format(mask));
            let p = penalty(&m, size);
            if p < best_penalty {
                best_penalty = p;
                best_modules = m;
            }
        }

        Ok(Qr { size, modules: best_modules })
    }

    /// Compact half-block rendering (black modules on white quiet zone so every phone camera reads it).
    pub fn render_half_blocks(&self) -> Vec<String> {
        let q = 2usize; // quiet zone modules
        let total = self.size + q * 2;
        let at = |x: usize, y: usize| -> bool {
            if x < q || y < q || x >= q + self.size || y >= q + self.size {
                false
            } else {
                self.modules[(y - q) * self.size + (x - q)]
            }
        };
        let mut lines = Vec::with_capacity((total + 1) / 2);
        let mut y = 0;
        while y < total {
            let mut line = String::with_capacity(total * 3);
            for x in 0..total {
                let top = at(x, y);
                let bot = if y + 1 < total { at(x, y + 1) } else { false };
                // Caller paints white bg + black fg: dark module = ink (`█`/`▀`/`▄`), light = space.
                line.push(match (top, bot) {
                    (false, false) => ' ',
                    (true, false) => '▀',
                    (false, true) => '▄',
                    (true, true) => '█',
                });
            }
            lines.push(line);
            y += 2;
        }
        lines
    }
}

fn mask_bit(mask: usize, x: usize, y: usize) -> bool {
    match mask {
        0 => (x + y) % 2 == 0,
        1 => y % 2 == 0,
        2 => x % 3 == 0,
        3 => (x + y) % 3 == 0,
        4 => ((y / 2) + (x / 3)) % 2 == 0,
        5 => ((x * y) % 2) + ((x * y) % 3) == 0,
        6 => (((x * y) % 2) + ((x * y) % 3)) % 2 == 0,
        _ => (((x + y) % 2) + ((x * y) % 3)) % 2 == 0,
    }
}

fn apply_format(m: &mut [bool], size: usize, fmt: u32) {
    // Top-left around finder
    let coords1 = [
        (8, 0), (8, 1), (8, 2), (8, 3), (8, 4), (8, 5), (8, 7), (8, 8),
        (7, 8), (5, 8), (4, 8), (3, 8), (2, 8), (1, 8), (0, 8),
    ];
    for (i, &(x, y)) in coords1.iter().enumerate() {
        m[y * size + x] = ((fmt >> i) & 1) != 0;
    }
    // Split along bottom-left and top-right
    for i in 0..8 {
        m[8 * size + (size - 1 - i)] = ((fmt >> i) & 1) != 0;
    }
    for i in 8..15 {
        m[(size - 15 + i) * size + 8] = ((fmt >> i) & 1) != 0;
    }
}

fn penalty(m: &[bool], size: usize) -> usize {
    let mut score = 0usize;
    let at = |x: usize, y: usize| m[y * size + x];
    // Rule 1: runs of 5+
    for row in 0..size {
        let mut run = 1;
        for col in 1..size {
            if at(col, row) == at(col - 1, row) {
                run += 1;
            } else {
                if run >= 5 { score += 3 + (run - 5); }
                run = 1;
            }
        }
        if run >= 5 { score += 3 + (run - 5); }
    }
    for col in 0..size {
        let mut run = 1;
        for row in 1..size {
            if at(col, row) == at(col, row - 1) {
                run += 1;
            } else {
                if run >= 5 { score += 3 + (run - 5); }
                run = 1;
            }
        }
        if run >= 5 { score += 3 + (run - 5); }
    }
    // Rule 2: 2x2 blocks
    for y in 0..size - 1 {
        for x in 0..size - 1 {
            let v = at(x, y);
            if v == at(x + 1, y) && v == at(x, y + 1) && v == at(x + 1, y + 1) {
                score += 3;
            }
        }
    }
    // Rule 4: balance
    let dark = m.iter().filter(|&&v| v).count();
    let pct = dark * 100 / (size * size);
    let k = ((pct as isize - 50).abs() / 5) as usize;
    score + k * 10
}

