//! Pure-Rust terminfo database parser, built-in term profiles, and `%` `tparm` evaluator (`C12`/`C22`).

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::protocol::is_modern_terminal;

/// Pre-defined terminfo entry with termcap (2-char) & terminfo names.
#[derive(Debug, Clone)]
pub struct TerminfoEntry {
    pub bools: HashMap<String, bool>,
    pub nums: HashMap<String, i32>,
    pub strs: HashMap<String, String>,
}

// Standard SVr4 / terminfo boolean names ordered by standard terminfo index.
const BOOL_NAMES: &[&str] = &[
    "bw", "am", "xsb", "xhp", "xenl", "eo", "gn", "hc", "km", "hs", "in", "db", "da", "mir",
    "msgr", "os", "eslok", "xt", "hz", "ul", "xon", "nxon", "mc5i", "chts", "nrrmc", "npc",
    "ndscr", "ccc", "bce", "hls", "xhpa", "crxm", "daisy", "xvpa", "sam", "cpix", "lpix",
];

// Standard SVr4 / terminfo numeric names ordered by standard terminfo index.
const NUM_NAMES: &[&str] = &[
    "cols", "it", "lines", "lm", "xmc", "pb", "vt", "wsl", "nlab", "lh", "lw", "ma", "wnum",
    "colors", "pairs", "ncv", "bufsz", "spinv", "spinh", "maddr", "mjump", "mcs", "mls", "npins",
    "orc", "orl", "orhi", "orvi", "cps", "widcs", "btns", "bitwin", "bitype",
];

// Standard SVr4 / terminfo string names ordered by standard terminfo index.
const STR_NAMES: &[&str] = &[
    "cbt", "bel", "cr", "csr", "tbc", "clear", "el", "ed", "hpa", "cmdch", "cup", "cud1",
    "home", "civis", "cub1", "mrcup", "cnorm", "cuf1", "ll", "cuu1", "cvvis", "dch1", "dl1",
    "dsl", "hd", "smacs", "blink", "bold", "smcup", "smdc", "dim", "smir", "invis", "prot",
    "rev", "smso", "smul", "ech", "rmacs", "sgr0", "rmcup", "rmdc", "rmir", "rmso", "rmul",
    "flash", "ff", "fsl", "is1", "is2", "is3", "if", "ich1", "il1", "ip", "kbs", "ktbc",
    "kclr", "kctab", "kdch1", "kdl1", "kcud1", "krmir", "kel", "ked", "kf0", "kf1", "kf10",
    "kf2", "kf3", "kf4", "kf5", "kf6", "kf7", "kf8", "kf9", "khome", "kich1", "kil1", "kcub1",
    "kll", "knp", "kpp", "kcuf1", "kind", "kri", "khts", "kcuu1", "rmkx", "smkx", "lf0", "lf1",
    "lf10", "lf2", "lf3", "lf4", "lf5", "lf6", "lf7", "lf8", "lf9", "rmm", "smm", "nel", "pad",
    "dch", "dl", "cud", "ich", "indn", "il", "cub", "cuf", "rin", "cuu", "pfkey", "pfloc",
    "pfx", "mc0", "mc4", "mc5", "rep", "rs1", "rs2", "rs3", "rf", "rc", "vpa", "sc", "ind", "ri",
    "sgr", "hts", "wind", "ht", "tsl", "uc", "hu", "iprog", "ka1", "ka3", "kb2", "kc1", "kc3",
    "mc5p", "rmp", "acsc", "pln", "kcbt", "smxon", "rmxon", "smam", "rmam", "xonc", "xoffc",
    "enacs", "smln", "rmln", "kbeg", "kcan", "kclo", "kcmd", "kcpy", "kcrt", "kend", "kent",
    "kext", "kfnd", "khlp", "kmrk", "kmsg", "kmov", "knxt", "kopn", "kopt", "kprv", "kprt",
    "krdo", "kref", "krfr", "krpl", "krst", "kres", "ksav", "kspd", "kund", "kBEG", "kCAN",
    "kCMD", "kCPY", "kCRT", "kDC", "kDL", "kslt", "kEND", "kEOL", "kEXT", "kFND", "kHLP",
    "kHOM", "kIC", "kLFT", "kMSG", "kMOV", "kNXT", "kOPT", "kPRV", "kPRT", "kRDO", "kRPL",
    "kRIT", "kRES", "kSAV", "kSPD", "kUND", "rfi", "kf11", "kf12", "kf13", "kf14", "kf15",
    "kf16", "kf17", "kf18", "kf19", "kf20", "kf21", "kf22", "kf23", "kf24", "kf25", "kf26",
    "kf27", "kf28", "kf29", "kf30", "kf31", "kf32", "kf33", "kf34", "kf35", "kf36", "kf37",
    "kf38", "kf39", "kf40", "kf41", "kf42", "kf43", "kf44", "kf45", "kf46", "kf47", "kf48",
    "kf49", "kf50", "kf51", "kf52", "kf53", "kf54", "kf55", "kf56", "kf57", "kf58", "kf59",
    "kf60", "kf61", "kf62", "kf63", "el1", "mgc", "smgl", "smgr", "fln", "sclk", "dclk",
    "rmclk", "cwin", "wingo", "hup", "dial", "qdial", "tone", "pulse", "hook", "pause", "wait",
    "u0", "u1", "u2", "u3", "u4", "u5", "u6", "u7", "u8", "u9", "op", "oc", "initc", "initp",
    "scp", "setf", "setb", "cpi", "lpi", "chr", "cvr", "defc", "swidm", "sdrfq", "sitm", "slm",
    "smicm", "snlq", "snrmq", "sshm", "ssubm", "ssupm", "sum", "rwidm", "ritm", "rlm", "rmicm",
    "rshm", "rsubm", "rsupm", "rum", "mhpa", "mcud1", "mcub1", "mcuf1", "mvpa", "mcuu1", "porder",
    "mcud", "mcub", "mcuf", "mcuu", "scs", "smgb", "smgbp", "smglp", "smgrp", "smgt", "smgtp",
    "sbim", "scsd", "rbim", "rcsd", "subcs", "supcs", "docr", "zerom", "csnm", "kmous",
    "minfo", "reqmp", "getm", "setaf", "setab", "pfxl", "devt", "csin", "s0ds", "s1ds", "s2ds",
    "s3ds", "smglr", "smgtb", "birep", "binel", "bicr", "colornm", "defbi", "endbi", "setcolor",
    "slines", "dispc", "smpch", "rmpch", "smsc", "rmsc", "pctrm", "scesc", "scesa", "ehhlm",
    "elhlm", "elohlm", "erhlm", "ethlm", "evhlm", "sgr1", "slength", "OTi2", "OTrs", "OTnl",
    "OTbc", "OTko", "OTma", "OTG2", "OTG3", "OTG1", "OTG4", "OTGR", "OTGL", "OTGU", "OTGD",
    "OTGH", "OTGV", "OTGC", "meml", "memu", "box1",
];

fn termcap_to_terminfo(cap: &str) -> &str {
    match cap {
        "co" => "cols",
        "li" => "lines",
        "Co" => "colors",
        "pa" => "pairs",
        "NC" => "ncv",
        "tw" => "it",
        "am" => "am",
        "xn" => "xenl",
        "bs" => "bs",
        "db" => "db",
        "hz" => "hz",
        "in" => "in",
        "km" => "km",
        "mi" => "mir",
        "ms" => "msgr",
        "ul" => "ul",
        "xt" => "xt",
        "al" => "il1",
        "AL" => "il",
        "bl" => "bel",
        "bt" => "cbt",
        "cd" => "ed",
        "ce" => "el",
        "cl" => "clear",
        "cm" => "cup",
        "cr" => "cr",
        "cs" => "csr",
        "cS" => "wind",
        "ch" => "hpa",
        "cv" => "vpa",
        "dc" => "dch1",
        "DC" => "dch",
        "dl" => "dl1",
        "DL" => "dl",
        "dm" => "smdc",
        "do" => "cud1",
        "DO" => "cud",
        "ed" => "rmdc",
        "ei" => "rmir",
        "ho" => "home",
        "ic" => "ich1",
        "IC" => "ich",
        "im" => "smir",
        "ip" => "ip",
        "ke" => "rmkx",
        "ks" => "smkx",
        "le" => "cub1",
        "LE" => "cub",
        "ll" => "ll",
        "nd" => "cuf1",
        "RI" => "cuf",
        "pc" => "pad",
        "rp" => "rep",
        "se" => "rmso",
        "sf" => "ind",
        "so" => "smso",
        "sr" => "ri",
        "ta" => "ht",
        "te" => "rmcup",
        "ti" => "smcup",
        "up" => "cuu1",
        "UP" => "cuu",
        "vb" => "flash",
        "ve" => "cnorm",
        "vi" => "civis",
        "vs" => "cvvis",
        "us" => "smul",
        "ue" => "rmul",
        "md" => "bold",
        "mh" => "dim",
        "mr" => "rev",
        "ZH" => "sitm",
        "ZR" => "ritm",
        "as" => "smacs",
        "ae" => "rmacs",
        "me" => "sgr0",
        "op" => "op",
        "AF" => "setaf",
        "AB" => "setab",
        "Sf" => "setf",
        "Sb" => "setb",
        "kb" => "kbs",
        "kD" => "kdch1",
        "kd" => "kcud1",
        "kl" => "kcub1",
        "kr" => "kcuf1",
        "ku" => "kcuu1",
        "kh" => "khome",
        "@7" => "kend",
        "kN" => "knp",
        "kP" => "kpp",
        "kI" => "kich1",
        "kB" => "kcbt",
        "k0" => "kf0",
        "k1" => "kf1",
        "k2" => "kf2",
        "k3" => "kf3",
        "k4" => "kf4",
        "k5" => "kf5",
        "k6" => "kf6",
        "k7" => "kf7",
        "k8" => "kf8",
        "k9" => "kf9",
        "k;" => "kf10",
        "F1" => "kf11",
        "F2" => "kf12",
        _ => cap,
    }
}

fn read_le_u16(b: &[u8], off: usize) -> Option<u16> {
    b.get(off..off + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}

fn read_le_i16(b: &[u8], off: usize) -> Option<i16> {
    b.get(off..off + 2).map(|s| i16::from_le_bytes([s[0], s[1]]))
}

fn read_le_i32(b: &[u8], off: usize) -> Option<i32> {
    b.get(off..off + 4)
        .map(|s| i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn cstr_at(tbl: &[u8], off: usize) -> Option<String> {
    if off >= tbl.len() {
        return None;
    }
    let end = tbl[off..].iter().position(|&b| b == 0)?;
    Some(String::from_utf8_lossy(&tbl[off..off + end]).into_owned())
}

/// Parse compiled terminfo binary (legacy 16-bit `0o432` or extended 32-bit `0o1036`).
pub fn parse_terminfo_binary(bytes: &[u8]) -> Option<TerminfoEntry> {
    if bytes.len() < 12 {
        return None;
    }
    let magic = read_le_i16(bytes, 0)?;
    let num_width = match magic {
        0o432 => 2usize,
        0o1036 => 4usize,
        _ => return None,
    };
    let name_size = read_le_u16(bytes, 2)? as usize;
    let bool_count = read_le_u16(bytes, 4)? as usize;
    let num_count = read_le_u16(bytes, 6)? as usize;
    let str_count = read_le_u16(bytes, 8)? as usize;
    let str_table_size = read_le_u16(bytes, 10)? as usize;

    let mut pos = 12 + name_size;
    if pos + bool_count > bytes.len() {
        return None;
    }

    let mut bools = HashMap::new();
    for i in 0..bool_count {
        let val = bytes[pos + i] == 1;
        if let Some(&name) = BOOL_NAMES.get(i) {
            if val {
                bools.insert(name.to_string(), true);
            }
        }
    }
    pos += bool_count;
    if (pos & 1) != 0 {
        pos += 1;
    }

    let nums_bytes = num_count.checked_mul(num_width)?;
    if pos + nums_bytes > bytes.len() {
        return None;
    }
    let mut nums = HashMap::new();
    for i in 0..num_count {
        let val = if num_width == 2 {
            read_le_i16(bytes, pos + i * 2)? as i32
        } else {
            read_le_i32(bytes, pos + i * 4)?
        };
        if val >= 0 {
            if let Some(&name) = NUM_NAMES.get(i) {
                nums.insert(name.to_string(), val);
            }
        }
    }
    pos += nums_bytes;

    let str_off_bytes = str_count.checked_mul(2)?;
    if pos + str_off_bytes + str_table_size > bytes.len() {
        return None;
    }
    let str_tbl_start = pos + str_off_bytes;
    let str_tbl = &bytes[str_tbl_start..str_tbl_start + str_table_size];
    let mut strs = HashMap::new();
    for i in 0..str_count {
        let off = read_le_i16(bytes, pos + i * 2)?;
        if off >= 0 {
            if let Some(&name) = STR_NAMES.get(i) {
                if let Some(val) = cstr_at(str_tbl, off as usize) {
                    strs.insert(name.to_string(), val);
                }
            }
        }
    }
    pos = str_tbl_start + str_table_size;
    if (pos & 1) != 0 {
        pos += 1;
    }

    // Extended terminfo section (`Tc`, `RGB`, `Smulx`, `setrgbf`, etc.).
    if pos + 10 <= bytes.len() {
        let ext_bools = read_le_u16(bytes, pos)? as usize;
        let ext_nums = read_le_u16(bytes, pos + 2)? as usize;
        let ext_strs = read_le_u16(bytes, pos + 4)? as usize;
        let _ext_str_items = read_le_u16(bytes, pos + 6)? as usize;
        let ext_str_size = read_le_u16(bytes, pos + 8)? as usize;
        let mut epos = pos + 10;

        let ext_bool_slice = bytes.get(epos..epos + ext_bools);
        epos += ext_bools;
        if (epos & 1) != 0 {
            epos += 1;
        }
        let ext_num_off = epos;
        epos += ext_nums * num_width;
        let ext_str_off = epos;
        epos += ext_strs * 2;
        let ext_name_count = ext_bools + ext_nums + ext_strs;
        let ext_name_off = epos;
        epos += ext_name_count * 2;

        if epos + ext_str_size <= bytes.len() {
            let ext_tbl = &bytes[epos..epos + ext_str_size];
            let mut ext_str_cursor = 0usize;
            for i in 0..ext_strs {
                if let Some(off) = read_le_i16(bytes, ext_str_off + i * 2) {
                    if off >= 0 {
                        if let Some(s) = cstr_at(ext_tbl, off as usize) {
                            ext_str_cursor = ext_str_cursor.max((off as usize) + s.len() + 1);
                        }
                    }
                }
            }
            let name_tbl = if ext_str_cursor <= ext_tbl.len() {
                &ext_tbl[ext_str_cursor..]
            } else {
                &[][..]
            };

            let read_ext_name = |idx: usize| -> Option<String> {
                let noff = read_le_i16(bytes, ext_name_off + idx * 2)?;
                if noff < 0 {
                    return None;
                }
                cstr_at(name_tbl, noff as usize).or_else(|| cstr_at(ext_tbl, noff as usize))
            };

            if let Some(bs) = ext_bool_slice {
                for (i, &b) in bs.iter().enumerate() {
                    if b == 1 {
                        if let Some(name) = read_ext_name(i) {
                            bools.insert(name, true);
                        }
                    }
                }
            }
            for i in 0..ext_nums {
                let val = if num_width == 2 {
                    read_le_i16(bytes, ext_num_off + i * 2).unwrap_or(-1) as i32
                } else {
                    read_le_i32(bytes, ext_num_off + i * 4).unwrap_or(-1)
                };
                if val >= 0 {
                    if let Some(name) = read_ext_name(ext_bools + i) {
                        nums.insert(name, val);
                    }
                }
            }
            for i in 0..ext_strs {
                let off = read_le_i16(bytes, ext_str_off + i * 2).unwrap_or(-1);
                if off >= 0 {
                    if let Some(val) = cstr_at(ext_tbl, off as usize) {
                        if let Some(name) = read_ext_name(ext_bools + ext_nums + i) {
                            strs.insert(name, val);
                        }
                    }
                }
            }
        }
    }

    Some(TerminfoEntry { bools, nums, strs })
}

fn terminfo_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(ti) = env::var("TERMINFO") {
        if !ti.is_empty() {
            dirs.push(PathBuf::from(ti));
        }
    }
    if let Ok(home) = env::var("HOME") {
        if !home.is_empty() {
            dirs.push(Path::new(&home).join(".terminfo"));
        }
    }
    if let Ok(tis) = env::var("TERMINFO_DIRS") {
        for p in tis.split(':') {
            if !p.is_empty() {
                dirs.push(PathBuf::from(p));
            }
        }
    }
    dirs.push(PathBuf::from("/usr/share/terminfo"));
    dirs.push(PathBuf::from("/etc/terminfo"));
    dirs
}

/// Apply modern terminal extensions (styled undercurl, Tc hint) without disturbing legacy profiles.
fn enhance_modern_entry(term_name: &str, entry: &mut TerminfoEntry) {
    if is_modern_terminal(term_name) {
        entry
            .strs
            .entry("Smulx".into())
            .or_insert_with(|| "\x1b[4:%p1%dm".into());
        entry.bools.entry("Su".into()).or_insert(true);
        if term_name.contains("direct")
            || term_name.contains("kitty")
            || term_name.contains("ghostty")
            || term_name.contains("wezterm")
            || matches!(
                env::var("COLORTERM").as_deref(),
                Ok("truecolor" | "24bit")
            )
        {
            entry.bools.entry("Tc".into()).or_insert(true);
        }
    }
}

/// Built-in modern terminal profiles used cleanly if no terminfo DB file matches.
pub fn builtin_entry(term_name: &str) -> TerminfoEntry {
    let mut bools = HashMap::new();
    let mut nums = HashMap::new();
    let mut strs = HashMap::new();

    nums.insert("cols".into(), 80);
    nums.insert("lines".into(), 24);
    nums.insert("it".into(), 8);
    strs.insert("cr".into(), "\r".into());
    strs.insert("ind".into(), "\n".into());
    strs.insert("bel".into(), "\x07".into());
    strs.insert("cud1".into(), "\n".into());
    strs.insert("ht".into(), "\t".into());

    if term_name == "dumb" {
        bools.insert("am".into(), true);
        return TerminfoEntry { bools, nums, strs };
    }

    bools.insert("am".into(), true);
    bools.insert("xenl".into(), true);
    bools.insert("bce".into(), true);
    bools.insert("km".into(), true);
    bools.insert("mir".into(), true);
    bools.insert("msgr".into(), true);

    let colors = if term_name.contains("256color") || term_name.contains("direct") {
        if term_name.contains("direct") {
            16_777_216
        } else {
            256
        }
    } else if term_name.contains("color") || term_name.starts_with("xterm") {
        256
    } else {
        8
    };
    nums.insert("colors".into(), colors);
    nums.insert("pairs".into(), if colors > 8 { 65536 } else { 64 });

    strs.insert("clear".into(), "\x1b[H\x1b[2J".into());
    strs.insert("home".into(), "\x1b[H".into());
    strs.insert("cup".into(), "\x1b[%i%p1%d;%p2%dH".into());
    strs.insert("el".into(), "\x1b[K".into());
    strs.insert("ed".into(), "\x1b[J".into());
    strs.insert("cub1".into(), "\x08".into());
    strs.insert("cuf1".into(), "\x1b[C".into());
    strs.insert("cuu1".into(), "\x1b[A".into());
    strs.insert("cub".into(), "\x1b[%p1%dD".into());
    strs.insert("cuf".into(), "\x1b[%p1%dC".into());
    strs.insert("cuu".into(), "\x1b[%p1%dA".into());
    strs.insert("cud".into(), "\x1b[%p1%dB".into());
    strs.insert("csr".into(), "\x1b[%i%p1%d;%p2%dr".into());
    strs.insert("il1".into(), "\x1b[L".into());
    strs.insert("il".into(), "\x1b[%p1%dL".into());
    strs.insert("dl1".into(), "\x1b[M".into());
    strs.insert("dl".into(), "\x1b[%p1%dM".into());
    strs.insert("dch1".into(), "\x1b[P".into());
    strs.insert("dch".into(), "\x1b[%p1%dP".into());
    strs.insert("ich1".into(), "\x1b[@".into());
    strs.insert("ich".into(), "\x1b[%p1%d@".into());
    strs.insert("smso".into(), "\x1b[7m".into());
    strs.insert("rmso".into(), "\x1b[27m".into());
    strs.insert("smul".into(), "\x1b[4m".into());
    strs.insert("rmul".into(), "\x1b[24m".into());
    strs.insert("bold".into(), "\x1b[1m".into());
    strs.insert("dim".into(), "\x1b[2m".into());
    strs.insert("sitm".into(), "\x1b[3m".into());
    strs.insert("ritm".into(), "\x1b[23m".into());
    strs.insert("rev".into(), "\x1b[7m".into());
    strs.insert("sgr0".into(), "\x1b(B\x1b[m".into());
    strs.insert("smcup".into(), "\x1b[?1049h".into());
    strs.insert("rmcup".into(), "\x1b[?1049l".into());
    strs.insert("smkx".into(), "\x1b[?1h\x1b=".into());
    strs.insert("rmkx".into(), "\x1b[?1l\x1b>".into());
    strs.insert("civis".into(), "\x1b[?25l".into());
    strs.insert("cnorm".into(), "\x1b[?12l\x1b[?25h".into());
    strs.insert("cvvis".into(), "\x1b[?12;25h".into());
    strs.insert("op".into(), "\x1b[39;49m".into());
    strs.insert(
        "setaf".into(),
        "\x1b[%?%p1%{8}%<%t3%p1%d%e%p1%{16}%<%t9%p1%{8}%-%d%e38;5;%p1%d%;m".into(),
    );
    strs.insert(
        "setab".into(),
        "\x1b[%?%p1%{8}%<%t4%p1%d%e%p1%{16}%<%t10%p1%{8}%-%d%e48;5;%p1%d%;m".into(),
    );
    strs.insert("smxx".into(), "\x1b[9m".into());
    strs.insert("kbs".into(), "\x7f".into());
    strs.insert("kcuu1".into(), "\x1bOA".into());
    strs.insert("kcud1".into(), "\x1bOB".into());
    strs.insert("kcuf1".into(), "\x1bOC".into());
    strs.insert("kcub1".into(), "\x1bOD".into());
    strs.insert("khome".into(), "\x1bOH".into());
    strs.insert("kend".into(), "\x1bOF".into());
    strs.insert("kdch1".into(), "\x1b[3~".into());
    strs.insert("kich1".into(), "\x1b[2~".into());
    strs.insert("kpp".into(), "\x1b[5~".into());
    strs.insert("knp".into(), "\x1b[6~".into());

    let mut entry = TerminfoEntry { bools, nums, strs };
    enhance_modern_entry(term_name, &mut entry);
    entry
}

/// Load a compiled terminfo database entry for `term_name`, falling back cleanly.
pub fn load_terminfo(term_name: &str) -> TerminfoEntry {
    if !term_name.is_empty() {
        let first = term_name.as_bytes()[0];
        let hex_sub = format!("{first:02x}");
        let char_sub = String::from(first as char);
        for dir in terminfo_search_dirs() {
            for sub in [&char_sub, &hex_sub] {
                let candidate = dir.join(sub).join(term_name);
                if let Ok(bytes) = fs::read(&candidate) {
                    if let Some(mut entry) = parse_terminfo_binary(&bytes) {
                        enhance_modern_entry(term_name, &mut entry);
                        return entry;
                    }
                }
            }
        }
    }
    builtin_entry(term_name)
}

impl TerminfoEntry {
    pub fn get_flag_cap(&self, cap: &str) -> i32 {
        let ti = termcap_to_terminfo(cap);
        if self.bools.get(ti).copied().unwrap_or(false) {
            1
        } else {
            0
        }
    }

    pub fn get_num_cap(&self, cap: &str) -> i32 {
        let ti = termcap_to_terminfo(cap);
        self.nums.get(ti).copied().unwrap_or(-1)
    }

    pub fn get_str_cap(&self, cap: &str) -> Option<&str> {
        let ti = termcap_to_terminfo(cap);
        self.strs.get(ti).map(String::as_str)
    }
}

/// Evaluate a terminfo parameterized `%` capability template with up to 4 parameters.
pub fn evaluate_tparm(template: &str, args: [i32; 4]) -> String {
    let bytes = template.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 16);
    let mut params = [args[0], args[1], args[2], args[3], 0, 0, 0, 0, 0];
    let mut stack: Vec<i32> = Vec::new();
    let mut dyn_vars = [0i32; 26];
    let mut static_vars = [0i32; 26];
    let mut i = 0usize;

    let pop = |stk: &mut Vec<i32>| -> i32 { stk.pop().unwrap_or(0) };

    while i < bytes.len() {
        if bytes[i] != b'%' {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        i += 1;
        if i >= bytes.len() {
            break;
        }
        match bytes[i] {
            b'%' => {
                out.push(b'%');
                i += 1;
            }
            b'p' => {
                i += 1;
                if i < bytes.len() && (b'1'..=b'9').contains(&bytes[i]) {
                    stack.push(params[(bytes[i] - b'1') as usize]);
                    i += 1;
                }
            }
            b'i' => {
                params[0] = params[0].saturating_add(1);
                params[1] = params[1].saturating_add(1);
                i += 1;
            }
            b'{' => {
                i += 1;
                let start = i;
                while i < bytes.len() && bytes[i] != b'}' {
                    i += 1;
                }
                let val = core::str::from_utf8(&bytes[start..i])
                    .ok()
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(0);
                stack.push(val);
                if i < bytes.len() {
                    i += 1;
                }
            }
            b'\'' => {
                if i + 2 < bytes.len() && bytes[i + 2] == b'\'' {
                    stack.push(bytes[i + 1] as i32);
                    i += 3;
                } else {
                    i += 1;
                }
            }
            b'P' | b'g' => {
                let is_set = bytes[i] == b'P';
                i += 1;
                if i < bytes.len() {
                    let ch = bytes[i];
                    i += 1;
                    if ch.is_ascii_lowercase() {
                        let idx = (ch - b'a') as usize;
                        if is_set {
                            dyn_vars[idx] = pop(&mut stack);
                        } else {
                            stack.push(dyn_vars[idx]);
                        }
                    } else if ch.is_ascii_uppercase() {
                        let idx = (ch - b'A') as usize;
                        if is_set {
                            static_vars[idx] = pop(&mut stack);
                        } else {
                            stack.push(static_vars[idx]);
                        }
                    }
                }
            }
            b'd' => {
                let v = pop(&mut stack);
                out.extend_from_slice(v.to_string().as_bytes());
                i += 1;
            }
            b'x' | b'X' => {
                let upper = bytes[i] == b'X';
                let v = pop(&mut stack);
                let formatted = if upper {
                    format!("{v:X}")
                } else {
                    format!("{v:x}")
                };
                out.extend_from_slice(formatted.as_bytes());
                i += 1;
            }
            b'0'..=b'9' => {
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                let width: usize = core::str::from_utf8(&bytes[start..i])
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
                let kind = bytes.get(i).copied().unwrap_or(b'd');
                if i < bytes.len() {
                    i += 1;
                }
                let v = pop(&mut stack);
                let zero_pad = bytes[start] == b'0';
                let s = match (kind, zero_pad) {
                    (b'x', true) => format!("{v:0width$x}"),
                    (b'x', false) => format!("{v:width$x}"),
                    (b'X', true) => format!("{v:0width$X}"),
                    (b'X', false) => format!("{v:width$X}"),
                    (_, true) => format!("{v:0width$}"),
                    (_, false) => format!("{v:width$}"),
                };
                out.extend_from_slice(s.as_bytes());
            }
            b'c' => {
                let v = (pop(&mut stack) & 0xFF) as u8;
                out.push(if v == 0 { 0x80 } else { v });
                i += 1;
            }
            b'+' => {
                let b = pop(&mut stack);
                let a = pop(&mut stack);
                stack.push(a.wrapping_add(b));
                i += 1;
            }
            b'-' => {
                let b = pop(&mut stack);
                let a = pop(&mut stack);
                stack.push(a.wrapping_sub(b));
                i += 1;
            }
            b'*' => {
                let b = pop(&mut stack);
                let a = pop(&mut stack);
                stack.push(a.wrapping_mul(b));
                i += 1;
            }
            b'/' => {
                let b = pop(&mut stack);
                let a = pop(&mut stack);
                stack.push(if b == 0 { 0 } else { a.wrapping_div(b) });
                i += 1;
            }
            b'm' => {
                let b = pop(&mut stack);
                let a = pop(&mut stack);
                stack.push(if b == 0 { 0 } else { a.wrapping_rem(b) });
                i += 1;
            }
            b'&' => {
                let b = pop(&mut stack);
                let a = pop(&mut stack);
                stack.push(a & b);
                i += 1;
            }
            b'|' => {
                let b = pop(&mut stack);
                let a = pop(&mut stack);
                stack.push(a | b);
                i += 1;
            }
            b'^' => {
                let b = pop(&mut stack);
                let a = pop(&mut stack);
                stack.push(a ^ b);
                i += 1;
            }
            b'=' => {
                let b = pop(&mut stack);
                let a = pop(&mut stack);
                stack.push(i32::from(a == b));
                i += 1;
            }
            b'>' => {
                let b = pop(&mut stack);
                let a = pop(&mut stack);
                stack.push(i32::from(a > b));
                i += 1;
            }
            b'<' => {
                let b = pop(&mut stack);
                let a = pop(&mut stack);
                stack.push(i32::from(a < b));
                i += 1;
            }
            b'!' => {
                let a = pop(&mut stack);
                stack.push(i32::from(a == 0));
                i += 1;
            }
            b'~' => {
                let a = pop(&mut stack);
                stack.push(!a);
                i += 1;
            }
            b'A' => {
                let b = pop(&mut stack);
                let a = pop(&mut stack);
                stack.push(i32::from(a != 0 && b != 0));
                i += 1;
            }
            b'O' => {
                let b = pop(&mut stack);
                let a = pop(&mut stack);
                stack.push(i32::from(a != 0 || b != 0));
                i += 1;
            }
            b'?' | b';' => {
                i += 1;
            }
            b't' => {
                let cond = pop(&mut stack);
                i += 1;
                if cond == 0 {
                    // Skip to matching `%e` or `%;` at current nesting depth.
                    let mut depth = 0usize;
                    while i < bytes.len() {
                        if bytes[i] == b'%' && i + 1 < bytes.len() {
                            match bytes[i + 1] {
                                b'?' => depth += 1,
                                b'e' if depth == 0 => {
                                    i += 2;
                                    break;
                                }
                                b';' => {
                                    if depth == 0 {
                                        i += 2;
                                        break;
                                    }
                                    depth -= 1;
                                }
                                _ => {}
                            }
                            i += 2;
                        } else {
                            i += 1;
                        }
                    }
                }
            }
            b'e' => {
                i += 1;
                // True arm finished; skip to matching `%;`.
                let mut depth = 0usize;
                while i < bytes.len() {
                    if bytes[i] == b'%' && i + 1 < bytes.len() {
                        match bytes[i + 1] {
                            b'?' => depth += 1,
                            b';' => {
                                if depth == 0 {
                                    i += 2;
                                    break;
                                }
                                depth -= 1;
                            }
                            _ => {}
                        }
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            }
            _ => {
                i += 1;
            }
        }
    }

    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminfo_profiles_and_tparm_stack_machine() {
        let x256 = load_terminfo("xterm-256color");
        assert_eq!(x256.get_num_cap("Co"), 256);
        assert!(x256.get_str_cap("cup").is_some());
        assert_eq!(x256.get_str_cap("Smulx"), Some("\x1b[4:%p1%dm"));

        let cup = x256.get_str_cap("cup").unwrap();
        assert_eq!(evaluate_tparm(cup, [4, 9, 0, 0]), "\x1b[5;10H");

        let setaf = x256.get_str_cap("setaf").unwrap();
        assert_eq!(evaluate_tparm(setaf, [1, 0, 0, 0]), "\x1b[31m");
        assert_eq!(evaluate_tparm(setaf, [196, 0, 0, 0]), "\x1b[38;5;196m");

        let ul_color =
            "\x1b[58:2::%p1%{65536}%/%d:%p1%{256}%/%{255}%&%d:%p1%{255}%&%dm";
        assert_eq!(
            evaluate_tparm(ul_color, [0xff3366, 0, 0, 0]),
            "\x1b[58:2::255:51:102m"
        );

        // Synthetic legacy 16-bit binary terminfo header (0o432 = 0x011a).
        let mut raw = Vec::new();
        for v in [0x011au16, 4, 1, 1, 1, 2] {
            raw.extend_from_slice(&v.to_le_bytes());
        }
        raw.extend_from_slice(b"tst\0");
        raw.push(1);
        if raw.len() % 2 != 0 {
            raw.push(0);
        }
        raw.extend_from_slice(&80i16.to_le_bytes());
        raw.extend_from_slice(&0i16.to_le_bytes());
        raw.extend_from_slice(b"!\0");
        let parsed = parse_terminfo_binary(&raw).expect("valid legacy terminfo");
        assert_eq!(parsed.get_flag_cap("bw"), 1);
        assert_eq!(parsed.get_num_cap("co"), 80);
    }
}
