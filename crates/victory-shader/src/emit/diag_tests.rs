//! The `WAVE64-*` diagnostic lines (their shader label), the per-program switch for wave-wide
//! branches (`VICTORY_WAVE_WIDE_ALLOW`) and the error of a wave64 compute program that stays
//! a program of 64 lanes on a host of 32 (listed apart when its thread group is several
//! console waves).

use super::{
    NO_WAVE32, NO_WAVE32_SEVERAL_WAVES, diag_line, diag_once_line, digest_hex, lower,
    no_wave32_lowering, wide_allowed, with_diag_label,
};
use crate::native::{
    ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource,
};
use crate::{ShaderError, structure};

/// A compute program of a thread group of `threads` x 1 x 1 (no code: only its group is read).
fn group_of(threads: [u32; 3], wave64: bool) -> NativeProgram {
    NativeProgram {
        stage: HwStage::Cs,
        wave64,
        vgprs: 1,
        layout: vec![],
        used: vec![],
        io: StageIo::Cs(ComputeIo { rsrc2: 0, threads }),
        code: vec![],
    }
}

fn what(e: ShaderError) -> &'static str {
    match e {
        ShaderError::Unsupported { what, offset: 0 } => what,
        other => panic!("not the error of a program kept at 64 lanes: {other:?}"),
    }
}

#[test]
fn a_diagnostic_line_without_a_label_is_what_it_always_was() {
    assert_eq!(
        diag_line("WAVE64-RETRY", format_args!("local waves: wave {:?}", Some(64))),
        "WAVE64-RETRY local waves: wave Some(64)"
    );
    assert_eq!(
        diag_line("WAVE64-WHY", format_args!("group={} lds={} [{}]", 128, true, "v_mbcnt")),
        "WAVE64-WHY group=128 lds=true [v_mbcnt]"
    );
}

#[test]
fn a_label_goes_in_brackets_after_the_tag_and_ends_with_the_closure() {
    let inside = with_diag_label("water_shading:CS_X #5dc3b25986622949", || {
        diag_line("WAVE64-WIDE", format_args!("not tried: thread groups of {:?}", [128, 1, 1]))
    });
    assert_eq!(
        inside,
        "WAVE64-WIDE [water_shading:CS_X #5dc3b25986622949] not tried: thread groups of [128, 1, 1]"
    );
    // (the line's tag stays its first word, for a search on it)
    assert!(inside.starts_with("WAVE64-WIDE "));
    assert_eq!(diag_line("WAVE64-ID", format_args!("x")), "WAVE64-ID x");
}

#[test]
fn nested_labels_give_the_outer_one_back() {
    with_diag_label("outer", || {
        with_diag_label("inner", || assert_eq!(diag_line("T", format_args!("m")), "T [inner] m"));
        assert_eq!(diag_line("T", format_args!("m")), "T [outer] m");
    });
    assert_eq!(diag_line("T", format_args!("m")), "T m");
}

#[test]
fn a_label_is_given_back_when_the_closure_panics() {
    let caught = std::panic::catch_unwind(|| with_diag_label("lost", || panic!("a shader that panics")));
    assert!(caught.is_err());
    assert_eq!(diag_line("T", format_args!("m")), "T m");
}

#[test]
fn a_label_belongs_to_its_thread() {
    with_diag_label("this thread", || {
        let other = std::thread::spawn(|| diag_line("T", format_args!("m"))).join().unwrap();
        assert_eq!(other, "T m");
        assert_eq!(diag_line("T", format_args!("m")), "T [this thread] m");
    });
}

#[test]
fn a_digest_is_named_by_lowercase_hex() {
    let digest = [
        0x58, 0x1d, 0xab, 0x2c, 0xd8, 0xbc, 0xf2, 0x2e, 0x5c, 0x96, 0x4b, 0x98, 0xe9, 0x03, 0x48, 0xd1,
    ];
    assert_eq!(digest_hex(&digest), "581dab2cd8bcf22e5c964b98e90348d1");
}

#[test]
fn wave_wide_allow_names_programs_by_the_start_of_their_digest() {
    let digest = [
        0x58, 0x1d, 0xab, 0x2c, 0xd8, 0xbc, 0xf2, 0x2e, 0x5c, 0x96, 0x4b, 0x98, 0xe9, 0x03, 0x48, 0xd1,
    ];
    // the whole digest, or at least 8 hex digits of its start
    assert!(wide_allowed("581dab2cd8bcf22e5c964b98e90348d1", &digest));
    assert!(wide_allowed("581dab2c", &digest));
    // (any case, spaces around, among others)
    assert!(wide_allowed("00000000, 581DAB2C ,ffffffff", &digest));
    // not a start shorter than 8 digits: it would name programs by chance
    assert!(!wide_allowed("581dab2", &digest));
    assert!(!wide_allowed("5", &digest));
    // not another program, nor the middle of this one's digest, nor nothing at all
    assert!(!wide_allowed("581dab2d", &digest));
    assert!(!wide_allowed("d8bcf22e", &digest));
    assert!(!wide_allowed("", &digest));
    assert!(!wide_allowed(",,", &digest));
    // (a start longer than the digest names nothing)
    assert!(!wide_allowed("581dab2cd8bcf22e5c964b98e90348d100", &digest));
}

#[test]
fn a_wave64_program_of_one_console_wave_or_less_keeps_the_error_it_had() {
    for threads in [[1, 1, 1], [32, 1, 1], [64, 1, 1], [8, 8, 1], [4, 4, 4]] {
        assert_eq!(what(no_wave32_lowering(&group_of(threads, true))), NO_WAVE32, "{threads:?}");
    }
    assert_eq!(NO_WAVE32, "no wave32 lowering for this wave64 program");
}

#[test]
fn a_wave64_program_of_several_console_waves_is_listed_apart() {
    // the groups of the two programs of the 128- and 1024-thread kernels that stay refused
    for threads in [[128, 1, 1], [1024, 1, 1], [65, 1, 1], [16, 16, 1], [8, 8, 8]] {
        assert_eq!(
            what(no_wave32_lowering(&group_of(threads, true))),
            NO_WAVE32_SEVERAL_WAVES,
            "{threads:?}"
        );
    }
    // (the first part of the text stays what a search on the old text finds)
    assert!(NO_WAVE32_SEVERAL_WAVES.starts_with(NO_WAVE32));
    assert_ne!(NO_WAVE32_SEVERAL_WAVES, NO_WAVE32);
}

#[test]
fn a_line_is_printed_once_under_a_label_and_every_time_without() {
    let once = |m: &str| diag_once_line("WAVE64-SITE", format_args!("{m}"));
    with_diag_label("shader A", || {
        assert_eq!(once("v_mbcnt x2"), Some("WAVE64-SITE [shader A] v_mbcnt x2".to_owned()));
        assert_eq!(once("v_mbcnt x2"), None);
        assert!(once("v_readlane x1").is_some());
    });
    // another shader names the same sites again
    with_diag_label("shader B", || assert!(once("v_mbcnt x2").is_some()));
    // with no label there is nothing to tell shaders apart by: always printed
    assert!(once("v_mbcnt x2").is_some());
    assert!(once("v_mbcnt x2").is_some());
}

const S_ENDPGM: u32 = 0xBF81_0000;
const DS_WRITE_B32: u8 = 0x0D;
const DS_READ_B32: u8 = 0x36;

/// DS `op vdst, addr, data0` at offset 0.
const fn ds(op: u8, vdst: u8, addr: u8, data0: u8) -> [u32; 2] {
    [0x36 << 26 | (op as u32) << 18, (vdst as u32) << 24 | (data0 as u32) << 8 | addr as u32]
}

/// A wave64 compute program of `threads` threads with 512 bytes of LDS. The threads below s0
/// raise an LDS flag and, in a second branch inside theirs, read it back and write another
/// value (a read and a write in one lane-branch region). `readlane` puts a
/// `v_readlane_b32 s7, v1, 0` in the block every lane runs (`Some(false)`) or in the branch
/// (`Some(true)`).
fn flag_region_program(threads: u32, readlane: Option<bool>, flag_only: bool) -> NativeProgram {
    let mut body = vec![0x7E12_0280]; // v_mov_b32 v9, 0
    if readlane == Some(false) {
        body.extend_from_slice(&[0xD760_0007, 0x0001_0101]);
    }
    body.extend_from_slice(&ds(DS_WRITE_B32, 0, 9, 9));
    let mut branch = vec![0x7E04_0281]; // v_mov_b32 v2, 1
    if readlane == Some(true) {
        branch.extend_from_slice(&[0xD760_0007, 0x0001_0101]);
    }
    branch.extend_from_slice(&ds(DS_WRITE_B32, 0, 9, 2));
    let mut rest = ds(DS_READ_B32, 3, 9, 0).to_vec();
    rest.push(0x7E0C_02FF); // v_mov_b32 v6, lit
    rest.push(2);
    // (a flag region writes only the flag's own constant, which v2 holds; else another value)
    rest.extend_from_slice(&ds(DS_WRITE_B32, 0, 9, if flag_only { 2 } else { 6 }));
    branch.extend_from_slice(&[0xBF07_8001, 0xBF85_0000 | rest.len() as u32]);
    branch.extend_from_slice(&rest);
    body.extend_from_slice(&[0x7D88_0000, 0xBE8C_246A, 0xBF88_0000 | branch.len() as u32]);
    body.extend_from_slice(&branch);
    body.push(0xBEFE_040C); // s_mov_b64 exec, s[12:13]
    body.extend_from_slice(&ds(DS_READ_B32, 5, 9, 0));
    body.extend_from_slice(&[
        0x4A0A_0A81, // v_add_nc_u32 v5, 1, v5
        0x3402_0082, // v_lshlrev_b32 v1, 2, v0
        0x38 << 26 | 0x1C << 18 | 1 << 12,
        0x80 << 24 | 2 << 16 | 5 << 8 | 1, // buffer_store_dword v5, v1, s[8:11], 0 offen
    ]);
    let mut words = vec![
        0xBE85_0380, // s_mov_b32 s5, 0
        0x3D << 26 | 0x02 << 18 | 8 << 6 | 2,
        125 << 25, // s_load_dwordx4 s[8:11], s[4:5], 0
    ];
    words.extend_from_slice(&body);
    words.push(S_ENDPGM);
    NativeProgram {
        stage: HwStage::Cs,
        wave64: true,
        vgprs: 16,
        layout: vec![
            RootParam {
                root: RootType::Constants,
                table_offset_dwords: 0,
                sgprs: 4,
                base_register: 0,
                user_data: 0,
                slot: 0,
            },
            RootParam {
                root: RootType::Table,
                table_offset_dwords: 0,
                sgprs: 1,
                base_register: 0,
                user_data: 4,
                slot: 1,
            },
        ],
        used: vec![UsedResource {
            kind: ResourceType::Uav,
            root: RootType::Table,
            table_offset_dwords: 0,
            lower_bound: 0,
            stride: 0,
            dwords: 4,
            user_data: 4,
            slot: 1,
        }],
        io: StageIo::Cs(ComputeIo { rsrc2: 5 << 1 | 1 << 15, threads: [threads, 1, 1] }),
        code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
    }
}

fn sites_of(native: &NativeProgram) -> Vec<String> {
    let p = crate::spill::build(native).expect("build");
    let st = structure::structure(&p).expect("structure");
    lower::wave64_sites(&p, &st)
}

#[test]
fn a_region_that_reads_and_writes_lds_is_named_with_its_branch_and_accesses() {
    let sites = sites_of(&flag_region_program(128, None, false));
    assert_eq!(
        sites,
        ["LDS region B1,B2 (flag region: no, disjoint: no) around B0(s_cbranch_execz@0x20(B0)): \
          reads ds_read_b32@0x38(B2); writes ds_write_b32@0x28(B1) ds_write_b32@0x48(B2)"]
    );
}

#[test]
fn a_region_that_only_raises_a_flag_is_named_as_one() {
    let sites = sites_of(&flag_region_program(1024, None, true));
    assert_eq!(sites.len(), 1, "{sites:?}");
    assert!(sites[0].starts_with("LDS region B1,B2 (flag region: yes, disjoint: no) around B0("), "{sites:?}");
}

#[test]
fn a_lane_crossing_instruction_is_named_with_whether_every_lane_runs_it() {
    let all = sites_of(&flag_region_program(128, Some(false), false));
    assert!(all.contains(&"v_readlane x1: 0x10(B0,all)".to_owned()), "{all:?}");
    let lane = sites_of(&flag_region_program(128, Some(true), false));
    assert!(lane.iter().any(|l| l.starts_with("v_readlane x1: 0x") && l.ends_with(",lane)")), "{lane:?}");
    // none where the program has none
    let none = sites_of(&flag_region_program(128, None, false));
    assert!(none.iter().all(|l| !l.starts_with("v_")), "{none:?}");
}

#[test]
fn the_sites_of_a_program_do_not_depend_on_its_thread_group() {
    // (the group decides whether a region is refused, not where it is)
    let a = sites_of(&flag_region_program(64, Some(false), false));
    let b = sites_of(&flag_region_program(1024, Some(false), false));
    assert_eq!(a, b);
}

#[test]
fn asm_ranges_are_hex_offsets_and_what_is_not_a_range_is_left_out() {
    assert_eq!(lower::parse_asm_ranges("0x39a0-0x3c10"), [(0x39a0, 0x3c10)]);
    assert_eq!(lower::parse_asm_ranges(" 200 - 2ff , 0X10-0x10 "), [(0x200, 0x2ff), (0x10, 0x10)]);
    // reversed, a lone number, not hex, empty: left out; the others stay
    assert_eq!(lower::parse_asm_ranges("0x30-0x20,0x40,zz-10,,0x1-0x2"), [(0x1, 0x2)]);
    assert!(lower::parse_asm_ranges("").is_empty());
}

#[test]
fn the_asm_of_a_range_lists_its_instructions_in_order_with_their_block() {
    let native = flag_region_program(128, None, false);
    let p = crate::spill::build(&native).expect("build");
    // the sites of the region test: ds_write_b32@0x28(B1) ... ds_read_b32@0x38(B2)
    let lines = lower::wave64_asm(&p, &[(0x28, 0x38)], true);
    assert!(lines.len() >= 3, "{lines:?}");
    assert!(lines.windows(2).all(|w| {
        let off = |l: &String| usize::from_str_radix(l[2..l.find(' ').unwrap()].trim(), 16).unwrap();
        off(&w[0]) < off(&w[1])
    }));
    assert!(lines[0].starts_with("0x28 B1: ds_write_b32"), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("0x38 B2: ds_read_b32")), "{lines:?}");
    // nothing outside the ranges, and nothing for no range
    assert!(lines.iter().all(|l| !l.starts_with("0x48 ")));
    assert!(lower::wave64_asm(&p, &[], true).is_empty());
    assert!(lower::wave64_asm(&p, &[(0x10000, 0x20000)], true).is_empty());
}

// ---- the addresses of a region's LDS accesses (`lds_disjoint_region`) ----

/// An address the test program gives an LDS access.
#[derive(Clone, Copy)]
enum Addr {
    /// `v_mov_b32 vN, k` (an inline constant, 0..=64).
    Const(u32),
    /// `v_and_b32 vN, lit(mask), v0` (the thread's number, masked).
    Masked(u32),
    /// `v0`, the thread's number as it is.
    Thread,
}

/// The words that put `addr` in `v<reg>` (none for the thread's number, which is v0).
fn address_words(addr: Addr, reg: u32) -> (Vec<u32>, u32) {
    match addr {
        Addr::Const(k) => (vec![0x7E00_0000 | reg << 17 | 1 << 9 | (128 + k)], reg),
        Addr::Masked(mask) => (vec![0x3600_0000 | reg << 17 | 0xFF, mask], reg),
        Addr::Thread => (Vec::new(), 0),
    }
}

/// `ds_<op>`, with an offset of its own.
const fn ds_at(op: u8, vdst: u8, addr: u8, data0: u8, offset: u8) -> [u32; 2] {
    [0x36 << 26 | (op as u32) << 18 | offset as u32, (vdst as u32) << 24 | (data0 as u32) << 8 | addr as u32]
}

/// The shape of `flag_region_program` (B1 and B2 are one lane-branch region), the write in B1
/// at `write` and the read in B2 at `read`, each with an offset; `write_op` is the DS opcode of
/// the write (`DS_WRITE_B32` or another).
fn address_region_program(write: (Addr, u8), read: (Addr, u8), write_op: u8) -> NativeProgram {
    guarded_address_region_program(write, read, write_op, false)
}

/// [`address_region_program`], with `guarded` the write's address put in its register by lanes
/// under a narrowed EXEC (`s_and_saveexec_b64`, with no branch), which is restored before the
/// write: the lanes the narrowing left out hold whatever was in the register before.
fn guarded_address_region_program(
    write: (Addr, u8),
    read: (Addr, u8),
    write_op: u8,
    guarded: bool,
) -> NativeProgram {
    let (mut w_words, w_reg) = address_words(write.0, 8);
    if guarded {
        // another condition than the branch's, so that EXEC really narrows
        w_words.splice(0..0, [0x7D88_0001, 0xBE8E_246A]); // v_cmp_gt_u32 vcc, s1, v0; s_and_saveexec_b64 s[14:15], vcc
        w_words.push(0xBEFE_040E); // s_mov_b64 exec, s[14:15]
    }
    let (r_words, r_reg) = address_words(read.0, 7);
    let mut rest = r_words;
    rest.extend_from_slice(&ds_at(DS_READ_B32, 3, r_reg as u8, 0, read.1));
    let mut branch = vec![0x7E04_0281]; // v_mov_b32 v2, 1
    branch.extend_from_slice(&w_words);
    branch.extend_from_slice(&ds_at(write_op, 0, w_reg as u8, 2, write.1));
    branch.extend_from_slice(&[0xBF07_8001, 0xBF85_0000 | rest.len() as u32]);
    branch.extend_from_slice(&rest);
    let mut body = vec![0x7D88_0000, 0xBE8C_246A, 0xBF88_0000 | branch.len() as u32];
    body.extend_from_slice(&branch);
    body.push(0xBEFE_040C); // s_mov_b64 exec, s[12:13]
    let mut words = vec![0xBE85_0380, 0x3D << 26 | 0x02 << 18 | 8 << 6 | 2, 125 << 25];
    words.extend_from_slice(&body);
    words.push(S_ENDPGM);
    let mut native = flag_region_program(128, None, false);
    native.code = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    native
}

/// Whether the accesses of B1 and B2 of `native` miss each other by address.
fn disjoint(native: &NativeProgram) -> bool {
    let p = crate::spill::build(native).expect("build");
    let st = structure::structure(&p).expect("structure");
    lower::lds_disjoint_region(&p, &st, &[1, 2])
}

#[test]
fn a_read_and_a_write_at_different_constants_miss_each_other() {
    // the shader's own: the counter at byte 4 is added to, the count at byte 0 is read
    let p = address_region_program((Addr::Const(0), 4), (Addr::Const(0), 0), 0x20);
    assert!(disjoint(&p));
    // (the region is the one the sites name, and the ops are the ones meant)
    let built = crate::spill::build(&p).unwrap();
    let names: Vec<&str> = built.blocks[1].insts.iter().chain(&built.blocks[2].insts).map(|i| i.name()).collect();
    assert!(names.contains(&"ds_add_rtn_u32") && names.contains(&"ds_read_b32"), "{names:?}");
    assert!(disjoint(&address_region_program((Addr::Const(0), 4), (Addr::Const(8), 0), DS_WRITE_B32)));
}

#[test]
fn accesses_that_share_a_byte_do_not_miss_each_other() {
    // the same dword
    assert!(!disjoint(&address_region_program((Addr::Const(4), 0), (Addr::Const(4), 0), DS_WRITE_B32)));
    assert!(!disjoint(&address_region_program((Addr::Const(0), 4), (Addr::Const(4), 0), DS_WRITE_B32)));
    // one byte of overlap: bytes 3..=6 against 0..=3
    assert!(!disjoint(&address_region_program((Addr::Const(0), 3), (Addr::Const(0), 0), DS_WRITE_B32)));
    // next to each other (4..=7 against 0..=3) they do miss
    assert!(disjoint(&address_region_program((Addr::Const(0), 4), (Addr::Const(0), 0), DS_WRITE_B32)));
}

#[test]
fn a_masked_number_is_known_to_be_at_most_its_mask() {
    // the shader's own: bytes 16.. against the counter at 4..=7
    assert!(disjoint(&address_region_program((Addr::Const(0), 4), (Addr::Masked(0x1FFF_FFFC), 16), 0x20)));
    // a mask that reaches the written dword: 0..=0xff (and the offset) covers 4..=7
    assert!(!disjoint(&address_region_program((Addr::Const(0), 4), (Addr::Masked(0xFF), 0), 0x20)));
    // it misses once its offset has moved the whole range past
    assert!(disjoint(&address_region_program((Addr::Const(0), 4), (Addr::Masked(0xFF), 8), 0x20)));
    // a mask of 2^31 or more says nothing about a bound
    assert!(!disjoint(&address_region_program((Addr::Const(0), 4), (Addr::Masked(0xFFFF_FFFC), 16), 0x20)));
}

#[test]
fn an_address_nothing_bounds_or_an_access_of_another_shape_refuses_the_region() {
    // the thread's number as it is: anywhere
    assert!(!disjoint(&address_region_program((Addr::Const(0), 4), (Addr::Thread, 16), 0x20)));
    assert!(!disjoint(&address_region_program((Addr::Thread, 4), (Addr::Const(0), 0), 0x20)));
    // two dwords at once (ds_write2_b32): not looked at
    assert!(!disjoint(&address_region_program((Addr::Const(0), 4), (Addr::Const(8), 0), 0x0E)));
}

#[test]
fn a_region_with_no_write_or_no_read_is_not_taken_as_disjoint() {
    // (no such region reaches `lds_meetings`; the function does not say yes to one)
    let p = address_region_program((Addr::Const(0), 4), (Addr::Const(8), 0), DS_WRITE_B32);
    let built = crate::spill::build(&p).unwrap();
    let st = structure::structure(&built).unwrap();
    assert!(!lower::lds_disjoint_region(&built, &st, &[0]), "block 0 has no LDS access of its own region");
    assert!(!lower::lds_disjoint_region(&built, &st, &[]));
}

#[test]
fn an_address_written_under_a_narrower_exec_is_not_known_for_the_lanes_left_out() {
    let (w, r) = ((Addr::Const(0), 4), (Addr::Const(0), 0));
    assert!(disjoint(&guarded_address_region_program(w, r, DS_WRITE_B32, false)));
    // the same addresses, the write's put in its register for some lanes only
    assert!(!disjoint(&guarded_address_region_program(w, r, DS_WRITE_B32, true)));
}

// ---- a reservation in LDS (`wave_local_with`) ----

/// How the test program makes its reservation.
#[derive(Clone, Copy)]
struct Reservation {
    /// Only the wave's first lane adds (else every lane that runs).
    first_lane_only: bool,
    /// `ds_add_rtn_u32` (else `ds_add_u32`, which returns no base).
    returns: bool,
    /// The first lane also writes another dword of LDS.
    extra_write: bool,
}

const WELL_DONE: Reservation = Reservation { first_lane_only: true, returns: true, extra_write: false };

/// The allocation idiom of a wave64 program, as the thread-group-of-1024 kernel makes it: the
/// first lane's number, the lane's number and its prefix over the lanes below, the count of the
/// lanes; the first lane adds the count to the counter at byte 4 of LDS and the wave's lanes
/// store at the base it got plus their prefix.
fn reservation_program(r: Reservation) -> NativeProgram {
    let mut w = vec![
        0xBE85_0380, // s_mov_b32 s5, 0
        0x3D << 26 | 0x02 << 18 | 8 << 6 | 2,
        125 << 25, // s_load_dwordx4 s[8:11], s[4:5], 0
        0xBE90_147E, // s_ff1_i32_b64 s16, exec
        0xD765_0002, 0x0001_00C1, // v_mbcnt_lo_u32_b32 v2, -1, 0
        0xD766_0004, 0x0002_04C1, // v_mbcnt_hi_u32_b32 v4, -1, v2
        0xBE94_047E, // s_mov_b64 s[20:21], exec
        0xD765_0003, 0x0001_007E, // v_mbcnt_lo_u32_b32 v3, exec_lo, 0
        0xD766_0002, 0x0002_067F, // v_mbcnt_hi_u32_b32 v2, exec_hi, v3
        0xBE92_107E, // s_bcnt1_i32_b64 s18, exec
    ];
    if r.first_lane_only {
        w.extend_from_slice(&[0xD492_007E, 0x0002_0810]); // v_cmpx_eq_i32 exec, s16, v4
    }
    w.extend_from_slice(&[0x7E06_0280, 0x7E0A_0212]); // v_mov_b32 v3, 0; v_mov_b32 v5, s18
    if r.returns {
        w.extend_from_slice(&ds_at(0x20, 3, 3, 5, 4)); // ds_add_rtn_u32 v3, v3, v5 offset:4
    } else {
        w.extend_from_slice(&ds_at(0x00, 0, 3, 5, 4)); // ds_add_u32 v3, v5 offset:4
    }
    if r.extra_write {
        w.extend_from_slice(&ds_at(DS_WRITE_B32, 0, 3, 0, 8)); // ds_write_b32 v3, v0 offset:8
    }
    if r.first_lane_only {
        w.push(0xBEFE_0414); // s_mov_b64 exec, s[20:21]
    }
    w.extend_from_slice(&[
        0x7E34_0503, // v_readfirstlane_b32 s26, v3
        0x4A04_041A, // v_add_nc_u32 v2, s26, v2
        0x340C_0482, // v_lshlrev_b32 v6, 2, v2
        0x38 << 26 | 0x1C << 18 | 1 << 12,
        0x8002_0006, // buffer_store_dword v0, v6, s[8:11], 0 offen
        S_ENDPGM,
    ]);
    let mut native = flag_region_program(1024, None, false);
    native.code = w.iter().flat_map(|x| x.to_le_bytes()).collect();
    native
}

/// What `wave_local_with` says of the program, and what is at the offset it names.
fn local_waves(r: Reservation, lds_reserve: bool) -> Result<(), (&'static str, String)> {
    let native = reservation_program(r);
    let p = crate::spill::build(&native).expect("build");
    let st = structure::structure(&p).expect("structure");
    lower::wave_local_with(&p, &st, lds_reserve).map_err(|(offset, why)| {
        let at = p.blocks.iter().flat_map(|b| &b.insts).find(|i| i.machine.offset == offset);
        (why, at.map_or("?".to_owned(), |i| i.name().to_owned()))
    })
}

const TOTAL: &str = "a count or sum over the wave used as data";

#[test]
fn a_reservation_in_lds_is_the_allocation_idiom_only_when_asked_for() {
    // as it always was: the count goes into an LDS atomic, which is not the idiom
    assert_eq!(local_waves(WELL_DONE, false), Err((TOTAL, "ds_add_rtn_u32".to_owned())));
    // with the switch it is
    assert_eq!(local_waves(WELL_DONE, true), Ok(()));
}

#[test]
fn a_reservation_in_lds_is_the_idiom_only_for_the_first_lane_and_with_a_base_returned() {
    // every lane adds its wave's count: the wave's sum is each lane's data
    let every_lane = Reservation { first_lane_only: false, ..WELL_DONE };
    assert_eq!(local_waves(every_lane, true), Err((TOTAL, "ds_add_rtn_u32".to_owned())));
    // an add that returns no base reserves nothing the lanes can store at
    let no_base = Reservation { returns: false, ..WELL_DONE };
    assert_eq!(
        local_waves(no_base, true),
        Err(("a value that depends on the wave on some paths only", "ds_add_u32".to_owned()))
    );
}

#[test]
fn the_first_lane_that_reserves_does_nothing_else_to_lds() {
    let extra = Reservation { extra_write: true, ..WELL_DONE };
    assert_eq!(
        local_waves(extra, true),
        Err(("a write by the wave's first lane other than its reservation", "ds_write_b32".to_owned()))
    );
}
