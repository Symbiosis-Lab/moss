//! Data packs: large read-only data the build reads, shipped as files beside
//! the binary rather than inside it, so the download stays small and only a
//! site that uses a feature ever reads its pack.
//!
//! A pack is the file `<name>-<sha12>.bin`. The first directory that holds it
//! wins: `$MOSS_PACK_DIR`, then the install's own pack folder, then the user
//! cache. Every read is checked against the sha256 compiled in here; a file
//! that fails the check is an error, never used.
//!
//! The Mac bundle ships one copy in Resources for both architectures.
//! Standalone binaries retain an embedded fallback.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pack {
    PlaceMap,
    Pele,
    InterRegular,
    InterBold,
    Hls,
    IcuSegmenter,
    KatexFonts,
}

// `static`, not `const`: a constant is copied into every codegen unit that reads it.
static PLACE_MAP: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/data/place-map/place-map-v1.bin.br"));
static PELE: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/data/pele/pele.global.js.br"));
static INTER_REGULAR: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/assets/fonts/Inter-Regular.otf.br"));
static INTER_BOLD: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/assets/fonts/Inter-Bold.otf.br"));
static HLS: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/assets/js/video/hls.js.br"));
static ICU_SEGMENTER: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/data/icu/segmenter.postcard.br"));
static KATEX_FONTS: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/data/katex/katex-fonts.tar.br"));

impl Pack {
    pub const ALL: [Pack; 7] = [Pack::PlaceMap, Pack::Pele, Pack::InterRegular, Pack::InterBold, Pack::Hls, Pack::IcuSegmenter, Pack::KatexFonts];

    pub fn name(self) -> &'static str {
        match self {
            Pack::PlaceMap => "place-map",
            Pack::Pele => "pele",
            Pack::InterRegular => "inter-regular",
            Pack::InterBold => "inter-bold",
            Pack::Hls => "hls",
            Pack::IcuSegmenter => "icu-segmenter",
            Pack::KatexFonts => "katex-fonts",
        }
    }

    /// What a site loses without the pack, for the error a person reads.
    pub fn feature(self) -> &'static str {
        match self {
            Pack::PlaceMap => "maps of places",
            Pack::Pele => "diagrams",
            Pack::InterRegular | Pack::InterBold => "share cards and diagram images",
            Pack::Hls => "streaming videos",
            Pack::IcuSegmenter => "word breaks for Chinese and Japanese search",
            Pack::KatexFonts => "equations",
        }
    }

    /// The sha256 of the pack file. `the_pinned_digest_is_the_source_files` keeps it true.
    pub fn sha256(self) -> &'static str {
        match self {
            Pack::PlaceMap => "68ae96a84bc9c703e302d325e28f0cf0300ac77285fce60219cc92d7aa159442",
            Pack::Pele => "49801d014ee6af50f60e634fa1328bc2ad4f55e9edce753775a573ab04856cc1",
            Pack::InterRegular => "f4d323fd4e6969f2949c5a391804af2f850a867b7a1938ec501ade1a242d4c70",
            Pack::InterBold => "82a619b443ccb2f7766b16555c755c7bed3361a71aebc84ccb533d659f1d3cd9",
            Pack::Hls => "9e755dafd66a88393e3fab6dcdb4f929c0a98dff7737bb2ab103c5ead14f30d9",
            Pack::IcuSegmenter => "62229095ba7af2b8a8cd748f2169d2ab38903e9d1a0efe68eb669cdeedf33fa4",
            Pack::KatexFonts => "97fb4e79ed84239c300f63f106cb06c59adbd5ceec0624492790d2ae128e6f17",
        }
    }

    pub fn file_name(self) -> String {
        let short: String = self.sha256().chars().take(12).collect();
        format!("{}-{short}.bin", self.name())
    }

    /// The pack's source file, relative to this crate.
    fn source(self) -> &'static str {
        match self {
            Pack::PlaceMap => "data/place-map/place-map-v1.bin.br",
            Pack::Pele => "data/pele/pele.global.js.br",
            Pack::InterRegular => "src/assets/fonts/Inter-Regular.otf.br",
            Pack::InterBold => "src/assets/fonts/Inter-Bold.otf.br",
            Pack::Hls => "src/assets/js/video/hls.js.br",
            Pack::IcuSegmenter => "data/icu/segmenter.postcard.br",
            Pack::KatexFonts => "data/katex/katex-fonts.tar.br",
        }
    }

    /// The desktop bundler stages these exact bytes before signing.
    pub fn embedded(self) -> &'static [u8] {
        match self {
            Pack::PlaceMap => PLACE_MAP,
            Pack::Pele => PELE,
            Pack::InterRegular => INTER_REGULAR,
            Pack::InterBold => INTER_BOLD,
            Pack::Hls => HLS,
            Pack::IcuSegmenter => ICU_SEGMENTER,
            Pack::KatexFonts => KATEX_FONTS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackError {
    Missing { pack: Pack, searched: Vec<PathBuf> },
    Mismatch { pack: Pack, path: PathBuf },
    Unreadable { pack: Pack, path: PathBuf, error: String },
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PackError::Missing { pack, searched } => {
                let files: Vec<String> = searched.iter().map(|d| d.display().to_string()).collect();
                write!(f, "{} need the data file {}, which is at none of: {} (set MOSS_PACK_DIR to the folder that holds it)", pack.feature(), pack.file_name(), files.join(", "))
            }
            PackError::Mismatch { pack, path } => write!(f, "{} need {}, which is damaged: its sha256 is not {}; delete it so moss reads a good copy", pack.feature(), path.display(), pack.sha256()),
            PackError::Unreadable { pack, path, error } => write!(f, "{} need {}, which could not be read: {error}", pack.feature(), path.display()),
        }
    }
}

impl PackError {
    /// The pack is not there: a build goes on without it, where a damaged one stops it.
    pub fn is_missing(&self) -> bool {
        matches!(self, PackError::Missing { .. })
    }
}

impl std::error::Error for PackError {}

/// The pack's bytes, read once per process. Only a good read is kept, so a
/// pack the person replaces after an error is read on the next call.
pub fn get(pack: Pack) -> Result<&'static [u8], PackError> {
    static CELLS: [OnceLock<Cow<'static, [u8]>>; Pack::ALL.len()] = [const { OnceLock::new() }; Pack::ALL.len()];
    let cell = &CELLS[pack as usize];
    if let Some(bytes) = cell.get() {
        return Ok(bytes);
    }
    let embedded = !cfg!(target_os = "macos") || option_env!("MOSS_MAC_PACK_DIR").is_none();
    let bytes = load(pack, &candidates(pack, std::env::current_exe().ok()), embedded)?;
    Ok(cell.get_or_init(|| bytes))
}

/// A brotli pack's bytes unpacked, kept per process like [`get`]: only a good read.
pub fn unpacked(pack: Pack) -> Result<&'static [u8], PackError> {
    static CELLS: [OnceLock<Vec<u8>>; Pack::ALL.len()] = [const { OnceLock::new() }; Pack::ALL.len()];
    let cell = &CELLS[pack as usize];
    if let Some(bytes) = cell.get() {
        return Ok(bytes);
    }
    let mut out = Vec::new();
    brotli::BrotliDecompress(&mut std::io::Cursor::new(get(pack)?), &mut out).expect("a pack that matches its digest unpacks");
    Ok(cell.get_or_init(|| out))
}

fn pack_dir() -> Option<PathBuf> {
    std::env::var_os("MOSS_PACK_DIR").filter(|d| !d.is_empty()).map(PathBuf::from)
}

/// The files that may hold the pack, in the order they are tried.
/// `exe` is the path moss was started by.
fn candidates(pack: Pack, exe: Option<PathBuf>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = pack_dir() {
        dirs.push(dir);
    }
    // macOS reports a linked moss by the link's path; the packs sit beside the binary.
    let exe = exe.map(|exe| exe.canonicalize().unwrap_or(exe));
    if let Some(exe_dir) = exe.and_then(|exe| exe.parent().map(Path::to_path_buf)) {
        // The CLI's `share/moss/packs`; a macOS app's `Contents/Resources`; beside the executable on Windows.
        dirs.push(exe_dir.join("../share/moss/packs"));
        dirs.push(exe_dir.join("../Resources/packs"));
        dirs.push(exe_dir.join("packs"));
    }
    if let Some(cache) = dirs::cache_dir() {
        dirs.push(cache.join("moss/packs"));
    }
    let mut files: Vec<PathBuf> = dirs.into_iter().map(|dir| dir.join(pack.file_name())).collect();
    // A development build reads the source tree, so tests need no setup. Never
    // in a release: it would bake the build machine's path into the binary.
    #[cfg(debug_assertions)]
    if !fallback_disabled() {
        files.push(Path::new(env!("CARGO_MANIFEST_DIR")).join(pack.source()));
    }
    files
}

fn load(pack: Pack, files: &[PathBuf], embedded_fallback: bool) -> Result<Cow<'static, [u8]>, PackError> {
    for file in files {
        if let Some(bytes) = read_checked(pack, file)? {
            return Ok(Cow::Owned(bytes));
        }
    }
    if embedded_fallback && !fallback_disabled() {
        return Ok(Cow::Borrowed(pack.embedded()));
    }
    crate::build::phase::record_pack_miss(pack.file_name());
    Err(PackError::Missing { pack, searched: files.to_vec() })
}

/// Under test, `MOSS_PACK_DIR` is the only source, so a miss shows that the
/// compiled-in copy and the source tree would hide.
fn fallback_disabled() -> bool {
    cfg!(any(test, feature = "test-fixtures")) && pack_dir().is_some()
}

/// `None` when the file is not there; an error when it is there but not this pack.
fn read_checked(pack: Pack, path: &Path) -> Result<Option<Vec<u8>>, PackError> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(PackError::Unreadable { pack, path: path.to_path_buf(), error: e.to_string() }),
    };
    if hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&bytes)) != pack.sha256() {
        return Err(PackError::Mismatch { pack, path: path.to_path_buf() });
    }
    Ok(Some(bytes))
}

#[cfg(test)]
#[path = "packs_miss_tests.rs"]
mod miss_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pinned_digest_is_the_source_files() {
        for pack in Pack::ALL {
            let source = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(pack.source())).unwrap();
            assert_eq!(hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&source)), pack.sha256(), "{pack:?}");
            assert_eq!(source, pack.embedded(), "{pack:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_moss_finds_the_packs_beside_the_binary() {
        for (binary, packs) in [("Contents/MacOS/moss", "Contents/Resources/packs"), ("bin/moss", "share/moss/packs")] {
            let install = tempfile::tempdir().unwrap();
            let (exe, pack) = (install.path().join(binary), install.path().join(packs).join(Pack::PlaceMap.file_name()));
            std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
            std::fs::create_dir_all(pack.parent().unwrap()).unwrap();
            std::fs::write(&exe, b"").unwrap();
            std::fs::write(&pack, Pack::PlaceMap.embedded()).unwrap();
            let elsewhere = tempfile::tempdir().unwrap();
            let link = elsewhere.path().join("moss");
            std::os::unix::fs::symlink(&exe, &link).unwrap();

            let real = Some(pack.canonicalize().unwrap());
            let files = candidates(Pack::PlaceMap, Some(link));
            assert!(files.iter().any(|file| file.canonicalize().ok() == real), "{binary}: {files:?}");
        }
    }

    /// `get` keeps its result per process, so this runs in a child with `MOSS_PACK_DIR` set.
    #[test]
    fn a_damaged_pack_is_read_again_once_replaced() {
        let name = "infra::packs::tests::a_damaged_pack_is_read_again_once_replaced";
        let Some(dir) = std::env::var_os("MOSS_PACK_DIR") else {
            let packs = tempfile::tempdir().unwrap();
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args([name, "--exact", "--nocapture", "--test-threads=1"])
                .env("MOSS_PACK_DIR", packs.path())
                .output()
                .unwrap();
            let out = format!("{}{}", String::from_utf8_lossy(&child.stdout), String::from_utf8_lossy(&child.stderr));
            assert!(child.status.success() && out.contains("1 passed"), "{out}");
            return;
        };
        let path = Path::new(&dir).join(Pack::PlaceMap.file_name());
        std::fs::write(&path, b"not the pack").unwrap();
        assert!(matches!(get(Pack::PlaceMap), Err(PackError::Mismatch { .. })));
        std::fs::write(&path, PLACE_MAP).unwrap();
        assert_eq!(get(Pack::PlaceMap), Ok(PLACE_MAP));
    }

    #[test]
    fn the_first_file_that_is_there_is_read() {
        let (empty, full) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(full.path().join("place-map-68ae96a84bc9.bin"), PLACE_MAP).unwrap();
        let files = [empty.path().join(Pack::PlaceMap.file_name()), full.path().join(Pack::PlaceMap.file_name())];
        assert!(matches!(load(Pack::PlaceMap, &files, false), Ok(Cow::Owned(bytes)) if bytes == PLACE_MAP));
    }

    #[test]
    fn a_file_that_fails_its_digest_is_an_error_not_a_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(Pack::PlaceMap.file_name());
        std::fs::write(&path, b"not the pack").unwrap();
        assert_eq!(load(Pack::PlaceMap, std::slice::from_ref(&path), true), Err(PackError::Mismatch { pack: Pack::PlaceMap, path }));
    }

    #[test]
    fn without_the_compiled_in_copy_a_missing_pack_names_the_feature_and_where_it_looked() {
        let dir = tempfile::tempdir().unwrap();
        let files = [dir.path().join(Pack::PlaceMap.file_name())];
        let error = load(Pack::PlaceMap, &files, false).unwrap_err();
        assert_eq!(error, PackError::Missing { pack: Pack::PlaceMap, searched: files.to_vec() });
        let text = error.to_string();
        assert!(text.contains("maps of places") && text.contains("MOSS_PACK_DIR") && text.contains(&files[0].display().to_string()), "{text}");
        assert!(matches!(load(Pack::PlaceMap, &files, true), Ok(Cow::Borrowed(_))), "the compiled-in copy answers until the files ship");
    }

    #[test]
    fn every_candidate_is_named_for_the_pack_and_a_debug_build_ends_in_the_source_tree() {
        let files = candidates(Pack::PlaceMap, std::env::current_exe().ok());
        assert!(files.iter().all(|f| f.ends_with(Pack::PlaceMap.file_name()) || f.ends_with(Pack::PlaceMap.source())));
        assert!(files.last().unwrap().ends_with(Pack::PlaceMap.source()));
    }
}
