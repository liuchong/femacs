//! Isolate dumps contain relocations relative to their linked executable.

use std::sync::OnceLock;

use crate::sys::sha256::Sha256Ctx;

/// Identify both the VM sources and the process image that owns the dump relocations.
pub fn portable_dump_fingerprint() -> Option<&'static [u8; 32]> {
    static FINGERPRINT: OnceLock<Option<[u8; 32]>> = OnceLock::new();
    FINGERPRINT
        .get_or_init(|| {
            let mut digest = Sha256Ctx::new_256();
            digest.process_bytes(&crate::VM_BUILD_FINGERPRINT);
            hash_image_identity(&mut digest)?;
            let mut fingerprint = [0; 32];
            digest.finish_256_into(&mut fingerprint);
            Some(fingerprint)
        })
        .as_ref()
}

#[cfg(target_os = "macos")]
fn hash_image_identity(digest: &mut Sha256Ctx) -> Option<()> {
    #[repr(C)]
    struct MachHeader64 {
        magic: u32,
        cpu_type: u32,
        cpu_subtype: u32,
        file_type: u32,
        command_count: u32,
        command_bytes: u32,
        flags: u32,
        reserved: u32,
    }

    unsafe extern "C" {
        fn _dyld_get_image_header(image_index: u32) -> *const MachHeader64;
    }

    // SAFETY: Dyld owns image zero, the main executable, for the life of this process.
    let header = unsafe { _dyld_get_image_header(0).as_ref() }?;
    if header.magic != 0xfeed_facf {
        return None;
    }
    // SAFETY: A loaded 64-bit Mach-O header is immediately followed by its validated load commands.
    let mut commands = unsafe {
        std::slice::from_raw_parts(
            std::ptr::from_ref(header).add(1).cast::<u8>(),
            header.command_bytes as usize,
        )
    };
    for _ in 0..header.command_count {
        let command = u32::from_ne_bytes(commands.get(..4)?.try_into().ok()?);
        let size = u32::from_ne_bytes(commands.get(4..8)?.try_into().ok()?) as usize;
        if size < 8 {
            return None;
        }
        let (entry, remaining) = commands.split_at_checked(size)?;
        const LC_UUID: u32 = 0x1b;
        if command == LC_UUID {
            digest.process_bytes(entry.get(8..24)?);
            return Some(());
        }
        commands = remaining;
    }
    None
}

#[cfg(not(target_os = "macos"))]
fn hash_image_identity(digest: &mut Sha256Ctx) -> Option<()> {
    use std::fs::File;
    use std::io::{BufRead, BufReader, Seek};

    #[cfg(target_os = "linux")]
    let mut image = File::open("/proc/self/exe").ok()?;
    #[cfg(not(target_os = "linux"))]
    let mut image = File::open(std::env::current_exe().ok()?).ok()?;

    #[cfg(target_os = "linux")]
    if hash_elf_build_id(&mut image, digest).is_some() {
        return Some(());
    }

    image.rewind().ok()?;
    let mut reader = BufReader::with_capacity(64 * 1024, image);
    loop {
        let bytes = reader.fill_buf().ok()?;
        if bytes.is_empty() {
            return Some(());
        }
        let size = bytes.len();
        digest.process_bytes(bytes);
        reader.consume(size);
    }
}

#[cfg(target_os = "linux")]
fn hash_elf_build_id(image: &mut std::fs::File, digest: &mut Sha256Ctx) -> Option<()> {
    use object::elf::{ELF_NOTE_GNU, FileHeader64, NT_GNU_BUILD_ID};
    use object::read::elf::{FileHeader, ProgramHeader};
    use object::{Endianness, ReadCache};

    let data = ReadCache::new(image);
    let header = FileHeader64::<Endianness>::parse(&data).ok()?;
    let endian = header.endian().ok()?;
    for segment in header.program_headers(endian, &data).ok()? {
        if let Some(mut notes) = segment.notes(endian, &data).ok()? {
            while let Some(note) = notes.next().ok()? {
                if note.name() == ELF_NOTE_GNU
                    && note.n_type(endian) == NT_GNU_BUILD_ID
                    && !note.desc().is_empty()
                {
                    digest.process_bytes(note.desc());
                    return Some(());
                }
            }
        }
    }
    None
}
