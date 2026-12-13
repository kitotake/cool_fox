//! Programs the console's compiler never wrote, translated: whatever they
//! hold, the translator answers with a shader or with an error, and does not
//! panic. A panic in it ends the title (it runs where a panic cannot unwind),
//! and a shader that does not translate is only a draw left out.
//!
//! The programs are built from random instructions that the decoder knows,
//! in a container of the `ACCC` form (a compute program in an `FSPX` blob),
//! from a fixed seed: the same programs on every run.

use std::panic::{AssertUnwindSafe, catch_unwind};

use super::translate;
use crate::dxbc::{self, FourCC};
use crate::gfx10;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn le(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// 1 to 16 instructions the decoder names, then `s_endpgm`; no branches
/// (their targets would mostly be outside the code).
fn code(rng: &mut Rng) -> Vec<u8> {
    // The encodings' top bits: SOP2, SOPK, SOP1, SOPC, SOPP, VOP1, VOP2,
    // VOPC, VOP3, SMEM, DS, MUBUF.
    const TOPS: [u32; 12] = [
        0x8000_0000,
        0xB000_0000,
        0xBE80_0000,
        0xBF00_0000,
        0xBF80_0000,
        0x7E00_0000,
        0x0000_0000,
        0x7C00_0000,
        0xD400_0000,
        0xF400_0000,
        0xD800_0000,
        0xE000_0000,
    ];
    let (want, mut got, mut out) = (1 + rng.below(16), 0, Vec::new());
    for _ in 0..400 {
        if got == want {
            break;
        }
        let top = TOPS[rng.below(TOPS.len())];
        let first = (top & 0xFF80_0000) | (rng.next() as u32 & 0x007F_FFFF);
        let second = rng.next() as u32;
        let mut words = Vec::new();
        for word in [first, second, second, 0xBF81_0000] {
            le(&mut words, word);
        }
        let Ok(list) = gfx10::decode(&words) else { continue };
        let Some(inst) = list.first() else { continue };
        let name = inst.name().unwrap_or("");
        let skipped = ["branch", "s_setpc", "s_swappc", "s_getpc", "s_trap"];
        if name.is_empty() || skipped.iter().any(|s| name.contains(s)) || inst.words.len() > 2 {
            continue;
        }
        out.extend_from_slice(&words[..4 * inst.words.len()]);
        got += 1;
    }
    le(&mut out, 0xBF81_0000);
    out
}

/// A compute program in an `FSPX` blob (see `native::fspx_program`).
fn fspx(rng: &mut Rng, code: &[u8]) -> Vec<u8> {
    let mut packet = vec![0u8; 0x1c];
    let threads: [u16; 3] = [[64, 1, 1], [8, 8, 1], [32, 1, 1], [128, 1, 1]][rng.below(4)];
    for (i, t) in threads.iter().enumerate() {
        packet[0x0c + 2 * i..0x0e + 2 * i].copy_from_slice(&t.to_le_bytes());
    }
    let wave32: u16 = if rng.below(2) == 0 { 0x10 } else { 0 };
    packet[0x12..0x14].copy_from_slice(&wave32.to_le_bytes());
    let rsrc1 = rng.next() as u32 & 0x3f;
    packet[0x14..0x18].copy_from_slice(&rsrc1.to_le_bytes());
    let rsrc2 = rng.next() as u32 & 0x00ff_ffff;
    packet[0x18..0x1c].copy_from_slice(&rsrc2.to_le_bytes());

    let mut meta = vec![0u8; 0x18];
    meta[0..4].copy_from_slice(&0x403u32.to_le_bytes());
    meta[8..12].copy_from_slice(&((code.len() / 4) as u32).to_le_bytes());
    for _ in 0..rng.below(4) {
        let mut record = vec![0u8; 32];
        record[0] = 0x41;
        record[4] = rng.below(5) as u8;
        record[5] = [1u8, 3, 4][rng.below(3)];
        record[8..12].copy_from_slice(&(rng.below(64) as u32).to_le_bytes());
        record[12..16].copy_from_slice(&(rng.below(8) as u32).to_le_bytes());
        record[20] = [4u8, 8][rng.below(2)];
        record[21] = rng.below(16) as u8;
        record[22] = rng.below(8) as u8;
        meta.extend(record);
    }
    let mut last = vec![0u8; 32];
    last[0] = 0x43;
    meta.extend(last);

    let mut blob = Vec::new();
    blob.extend_from_slice(b"FSPX");
    for word in [1, 3, 0] {
        le(&mut blob, word);
    }
    let first = 0x10 + 3 * 16;
    let entries = [(0u32, first, packet.len()), (6, first + packet.len(), code.len())];
    let meta_at = first + packet.len() + code.len();
    for (kind, offset, size) in entries.into_iter().chain([(7, meta_at, meta.len())]) {
        for word in [kind, offset as u32, size as u32, 0] {
            le(&mut blob, word);
        }
    }
    blob.extend(packet);
    blob.extend_from_slice(code);
    blob.extend(meta);
    let total = blob.len() as u32;
    blob[12..16].copy_from_slice(&total.to_le_bytes());
    blob
}

#[test]
fn random_programs_are_translated_or_refused_never_a_panic() {
    let (mut translated, mut refused) = (0, 0);
    for seed in [0x9E37_79B9_7F4A_7C15u64, 0x1234_5678_9ABC_DEF1, 0xD1B5_4A32_D192_ED03] {
        let mut rng = Rng(seed);
        for n in 0..1500 {
            let program = code(&mut rng);
            let part = fspx(&mut rng, &program);
            let container = dxbc::build(&[(FourCC::ACCC, &part)]);
            match catch_unwind(AssertUnwindSafe(|| translate(&container))) {
                Ok(Ok(_)) => translated += 1,
                Ok(Err(_)) => refused += 1,
                Err(_) => panic!("the translator panicked: seed {seed:#x}, program {n}: {program:02x?}"),
            }
        }
    }
    // The programs reach the translation, not only the parsers: some of them
    // are translated (about one in six).
    assert!(translated > 100, "{translated} translated, {refused} refused");
}
