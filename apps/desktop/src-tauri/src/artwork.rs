//! Offline local game artwork resolver:
//! 1. User-selected custom cover cached inside Nekod's `AppData/artwork/` (never touches game dirs)
//! 2. Steam `appcache/librarycache` local images
//! 3. Local cover files in the game's install directory (`cover.jpg`, `header.png`, etc.)
//! 4. Automatically extracted Windows `.exe` icon (64x64 RGBA PNG data URI, 100% offline)
//!
//! Strictly validates image sizes (<= 5 MiB) and magic bytes (JPEG/PNG/WEBP) without making
//! any external network requests.

use std::fs;
use std::path::{Path, PathBuf};

use nekod_game_detection::SteamDetector;
use nekod_trainer_manager::sha256_hex;
use serde::Serialize;

const MAX_ARTWORK_BYTES: usize = 5 * 1024 * 1024;
const CUSTOM_ARTWORK_EXTS: &[&str] = &["png", "jpg", "webp"];

#[derive(Debug, Clone, Default, Serialize)]
pub struct GameArtwork {
    pub thumbnail_data_uri: Option<String>,
    pub header_data_uri: Option<String>,
    #[serde(default)]
    pub has_custom_artwork: bool,
    #[serde(default)]
    pub source_kind: Option<String>,
}

fn custom_artwork_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("artwork")
}

fn custom_artwork_stem(library_key: &str) -> String {
    sha256_hex(library_key.trim().as_bytes())
}

fn find_custom_artwork_file(data_dir: &Path, library_key: &str) -> Option<PathBuf> {
    if library_key.trim().is_empty() {
        return None;
    }
    let dir = custom_artwork_dir(data_dir);
    let stem = custom_artwork_stem(library_key);
    for ext in CUSTOM_ARTWORK_EXTS {
        let candidate = dir.join(format!("{stem}.{ext}"));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Validates a user-selected local image file and caches a copy under `<data_dir>/artwork/`.
/// Never writes into the game's installation directory.
pub fn save_custom_game_artwork(
    data_dir: &Path,
    library_key: &str,
    source_path: &Path,
) -> Result<GameArtwork, String> {
    let trimmed_key = library_key.trim();
    if trimmed_key.is_empty() {
        return Err("无效的游戏标识（library_key 为空）。".to_owned());
    }
    let meta = fs::metadata(source_path)
        .map_err(|e| format!("无法读取所选封面文件 '{}': {e}", source_path.display()))?;
    if !meta.is_file() {
        return Err("请选择有效的图片文件（支持 PNG / JPG / WEBP）。".to_owned());
    }
    if meta.len() == 0 {
        return Err("所选图片文件为空。".to_owned());
    }
    if meta.len() as usize > MAX_ARTWORK_BYTES {
        return Err("图片大小超过 5 MB 限制，请选择更小的封面图。".to_owned());
    }

    let bytes = fs::read(source_path)
        .map_err(|e| format!("读取图片内容失败 '{}': {e}", source_path.display()))?;
    let (mime, ext) = detect_image_mime_and_ext(&bytes)
        .ok_or_else(|| "不支持的图片格式，仅支持有效的 PNG、JPEG 或 WEBP 图片。".to_owned())?;

    let cache_dir = custom_artwork_dir(data_dir);
    fs::create_dir_all(&cache_dir)
        .map_err(|e| format!("创建本地封面缓存目录失败 '{}': {e}", cache_dir.display()))?;

    let stem = custom_artwork_stem(trimmed_key);
    for old_ext in CUSTOM_ARTWORK_EXTS {
        let old_path = cache_dir.join(format!("{stem}.{old_ext}"));
        if old_path.is_file() {
            let _ = fs::remove_file(&old_path);
        }
    }

    let dest = cache_dir.join(format!("{stem}.{ext}"));
    fs::write(&dest, &bytes).map_err(|e| format!("写入本地封面缓存失败: {e}"))?;

    let uri = format!("data:{mime};base64,{}", encode_base64(&bytes));
    Ok(GameArtwork {
        thumbnail_data_uri: Some(uri.clone()),
        header_data_uri: Some(uri),
        has_custom_artwork: true,
        source_kind: Some("custom".to_owned()),
    })
}

/// Deletes any cached custom cover for `library_key` from `<data_dir>/artwork/`.
pub fn remove_custom_game_artwork(data_dir: &Path, library_key: &str) -> Result<bool, String> {
    let trimmed_key = library_key.trim();
    if trimmed_key.is_empty() {
        return Ok(false);
    }
    let cache_dir = custom_artwork_dir(data_dir);
    let stem = custom_artwork_stem(trimmed_key);
    let mut removed = false;
    for ext in CUSTOM_ARTWORK_EXTS {
        let p = cache_dir.join(format!("{stem}.{ext}"));
        if p.is_file() {
            fs::remove_file(&p).map_err(|e| format!("删除自定义封面缓存失败: {e}"))?;
            removed = true;
        }
    }
    Ok(removed)
}

/// Resolves offline artwork for a discovered game using the priority chain:
/// Custom AppData cover -> Steam librarycache -> game folder cover -> Windows `.exe` icon.
pub fn resolve_game_artwork(
    data_dir: Option<&Path>,
    library_key: Option<&str>,
    store_source: &str,
    store_app_id: Option<&str>,
    install_dir: &str,
    executable_path: Option<&str>,
) -> GameArtwork {
    let steam_roots = SteamDetector::from_system().steam_roots().to_vec();
    resolve_game_artwork_with_roots(
        data_dir,
        library_key,
        store_source,
        store_app_id,
        install_dir,
        executable_path,
        &steam_roots,
    )
}

pub fn resolve_game_artwork_with_roots(
    data_dir: Option<&Path>,
    library_key: Option<&str>,
    store_source: &str,
    store_app_id: Option<&str>,
    install_dir: &str,
    executable_path: Option<&str>,
    steam_roots: &[PathBuf],
) -> GameArtwork {
    // 1. User-selected custom cover cached inside Nekod's AppData
    if let (Some(dir), Some(key)) = (data_dir, library_key)
        && let Some(custom_path) = find_custom_artwork_file(dir, key)
        && let Some(uri) = load_image_data_uri(&custom_path)
    {
        return GameArtwork {
            thumbnail_data_uri: Some(uri.clone()),
            header_data_uri: Some(uri),
            has_custom_artwork: true,
            source_kind: Some("custom".to_owned()),
        };
    }

    let mut header_candidates: Vec<PathBuf> = Vec::new();
    let mut thumb_candidates: Vec<PathBuf> = Vec::new();
    let mut from_steam = false;

    // 2. Steam local appcache/librarycache
    if store_source.eq_ignore_ascii_case("steam")
        && let Some(app_id) = store_app_id
        && !app_id.is_empty()
        && app_id.chars().all(|c| c.is_ascii_digit())
    {
        from_steam = true;
        for root in steam_roots {
            let cache = root.join("appcache").join("librarycache");
            // Modern Steam nested layout (`librarycache/<appid>/...`) and classic flat layout
            let nested = cache.join(app_id);
            header_candidates.extend([
                nested.join("header.jpg"),
                nested.join("library_hero.jpg"),
                cache.join(format!("{app_id}_header.jpg")),
                cache.join(format!("{app_id}_library_hero.jpg")),
            ]);
            thumb_candidates.extend([
                nested.join("icon.jpg"),
                nested.join("header.jpg"),
                nested.join("library_600x900.jpg"),
                cache.join(format!("{app_id}_icon.jpg")),
                cache.join(format!("{app_id}_header.jpg")),
                cache.join(format!("{app_id}_library_600x900.jpg")),
            ]);
        }
    }

    // 3. Local cover files placed inside the game's install directory
    let dir = Path::new(install_dir);
    if dir.is_dir() {
        for name in [
            "header.jpg",
            "header.png",
            "cover.jpg",
            "cover.png",
            "cover.webp",
            "icon.png",
            "icon.jpg",
        ] {
            let p = dir.join(name);
            header_candidates.push(p.clone());
            thumb_candidates.push(p);
        }
    }

    let header_data_uri = header_candidates
        .iter()
        .find_map(|p| load_image_data_uri(p));
    let thumbnail_data_uri = thumb_candidates
        .iter()
        .find_map(|p| load_image_data_uri(p))
        .or_else(|| header_data_uri.clone());

    if thumbnail_data_uri.is_some() || header_data_uri.is_some() {
        return GameArtwork {
            thumbnail_data_uri,
            header_data_uri,
            has_custom_artwork: false,
            source_kind: Some(
                if from_steam {
                    "steam_cache"
                } else {
                    "local_file"
                }
                .to_owned(),
            ),
        };
    }

    // 4. Fallback: extract embedded Windows .exe icon offline
    if let Some(exe_path) = resolve_candidate_executable(install_dir, executable_path)
        && let Some(icon_uri) = extract_exe_icon_png_data_uri(&exe_path)
    {
        return GameArtwork {
            thumbnail_data_uri: Some(icon_uri.clone()),
            header_data_uri: Some(icon_uri),
            has_custom_artwork: false,
            source_kind: Some("exe_icon".to_owned()),
        };
    }

    GameArtwork::default()
}

fn resolve_candidate_executable(
    install_dir: &str,
    executable_path: Option<&str>,
) -> Option<PathBuf> {
    if let Some(raw) = executable_path.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(raw);
        if p.is_file() {
            return Some(p);
        }
        let joined = Path::new(install_dir).join(raw);
        if joined.is_file() {
            return Some(joined);
        }
    }

    let dir = Path::new(install_dir);
    if dir.is_file()
        && dir
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        return Some(dir.to_path_buf());
    }
    if !dir.is_dir() {
        return None;
    }

    let mut best: Option<(u64, PathBuf)> = None;
    let Ok(entries) = fs::read_dir(dir) else {
        return None;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file()
            || !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            continue;
        }
        let lower_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if is_auxiliary_executable(&lower_name) {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        if best.as_ref().is_none_or(|(best_size, _)| size > *best_size) {
            best = Some((size, path));
        }
    }
    best.map(|(_, p)| p)
}

fn is_auxiliary_executable(lower_name: &str) -> bool {
    const IGNORED_SUBSTRS: &[&str] = &[
        "unitycrashhandler",
        "crashreportclient",
        "crashpad",
        "unins",
        "uninstall",
        "vcredist",
        "dxsetup",
        "ue4prereq",
        "ueprereq",
        "bepinex",
        "dotnet",
        "notification_helper",
    ];
    IGNORED_SUBSTRS.iter().any(|k| lower_name.contains(k))
}

fn load_image_data_uri(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() as usize > MAX_ARTWORK_BYTES {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let (mime, _) = detect_image_mime_and_ext(&bytes)?;
    Some(format!("data:{mime};base64,{}", encode_base64(&bytes)))
}

fn detect_image_mime_and_ext(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some(("image/jpeg", "jpg"));
    }
    if bytes.len() >= 8 && bytes[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        return Some(("image/png", "png"));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(("image/webp", "webp"));
    }
    None
}

#[cfg(target_os = "windows")]
fn extract_exe_icon_png_data_uri(exe_path: &Path) -> Option<String> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    #[repr(C)]
    struct IconInfo {
        f_icon: i32,
        x_hotspot: u32,
        y_hotspot: u32,
        hbm_mask: *mut c_void,
        hbm_color: *mut c_void,
    }

    #[repr(C)]
    struct Bitmap {
        bm_type: i32,
        bm_width: i32,
        bm_height: i32,
        bm_width_bytes: i32,
        bm_planes: u16,
        bm_bits_pixel: u16,
        bm_bits: *mut c_void,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct RgbQuad {
        blue: u8,
        green: u8,
        red: u8,
        reserved: u8,
    }

    #[repr(C)]
    struct BitmapInfo {
        header: BitmapInfoHeader,
        colors: [RgbQuad; 1],
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn PrivateExtractIconsW(
            sz_file_name: *const u16,
            n_icon_index: i32,
            cx_icon: i32,
            cy_icon: i32,
            phicon: *mut *mut c_void,
            piconid: *mut u32,
            n_icons: u32,
            flags: u32,
        ) -> u32;
        fn GetIconInfo(hicon: *mut c_void, piconinfo: *mut IconInfo) -> i32;
        fn DestroyIcon(hicon: *mut c_void) -> i32;
        fn GetDC(hwnd: *mut c_void) -> *mut c_void;
        fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn GetObjectW(h: *mut c_void, c: i32, pv: *mut c_void) -> i32;
        fn GetDIBits(
            hdc: *mut c_void,
            hbm: *mut c_void,
            start: u32,
            c_lines: u32,
            lpv_bits: *mut c_void,
            lpbmi: *mut BitmapInfo,
            usage: u32,
        ) -> i32;
        fn DeleteObject(ho: *mut c_void) -> i32;
    }

    struct IconGuard(*mut c_void);
    impl Drop for IconGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: Valid HICON returned by `PrivateExtractIconsW`.
                unsafe {
                    DestroyIcon(self.0);
                }
            }
        }
    }

    struct GdiObjGuard(*mut c_void);
    impl Drop for GdiObjGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: Valid HBITMAP owned by caller after `GetIconInfo`.
                unsafe {
                    DeleteObject(self.0);
                }
            }
        }
    }

    struct DcGuard(*mut c_void);
    impl Drop for DcGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: Screen DC obtained from `GetDC(null)`.
                unsafe {
                    ReleaseDC(std::ptr::null_mut(), self.0);
                }
            }
        }
    }

    let wide: Vec<u16> = exe_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut hicon: *mut c_void = std::ptr::null_mut();
    let mut icon_id: u32 = 0;
    for desired in [64i32, 48i32, 32i32] {
        // SAFETY: Valid NUL-terminated UTF-16 path and output stack pointers.
        let extracted = unsafe {
            PrivateExtractIconsW(
                wide.as_ptr(),
                0,
                desired,
                desired,
                &mut hicon,
                &mut icon_id,
                1,
                0,
            )
        };
        if extracted > 0 && extracted != u32::MAX && !hicon.is_null() {
            break;
        }
        hicon = std::ptr::null_mut();
    }
    if hicon.is_null() {
        return None;
    }
    let _icon_guard = IconGuard(hicon);

    let mut info = IconInfo {
        f_icon: 0,
        x_hotspot: 0,
        y_hotspot: 0,
        hbm_mask: std::ptr::null_mut(),
        hbm_color: std::ptr::null_mut(),
    };
    // SAFETY: Valid HICON and stack-allocated `IconInfo`.
    if unsafe { GetIconInfo(hicon, &mut info) } == 0 {
        return None;
    }
    let _color_guard = GdiObjGuard(info.hbm_color);
    let _mask_guard = GdiObjGuard(info.hbm_mask);
    if info.hbm_color.is_null() {
        return None;
    }

    let mut bmp = Bitmap {
        bm_type: 0,
        bm_width: 0,
        bm_height: 0,
        bm_width_bytes: 0,
        bm_planes: 0,
        bm_bits_pixel: 0,
        bm_bits: std::ptr::null_mut(),
    };
    // SAFETY: Valid HBITMAP and exact `size_of::<Bitmap>()`.
    if unsafe {
        GetObjectW(
            info.hbm_color,
            std::mem::size_of::<Bitmap>() as i32,
            (&raw mut bmp).cast::<c_void>(),
        )
    } == 0
    {
        return None;
    }

    if bmp.bm_width <= 0 || bmp.bm_height <= 0 || bmp.bm_width > 256 || bmp.bm_height > 256 {
        return None;
    }
    let width = bmp.bm_width as u32;
    let height = bmp.bm_height as u32;

    // SAFETY: Read-only screen DC for `GetDIBits`.
    let hdc = unsafe { GetDC(std::ptr::null_mut()) };
    if hdc.is_null() {
        return None;
    }
    let _dc_guard = DcGuard(hdc);

    let mut bmi = BitmapInfo {
        header: BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: bmp.bm_width,
            bi_height: -bmp.bm_height, // top-down DIB
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0, // BI_RGB
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        },
        colors: [RgbQuad {
            blue: 0,
            green: 0,
            red: 0,
            reserved: 0,
        }],
    };

    let byte_len = (width as usize) * (height as usize) * 4;
    let mut bgra = vec![0u8; byte_len];
    // SAFETY: `bgra` holds `width * height * 4` bytes matching 32-bit `bmi`.
    let lines = unsafe {
        GetDIBits(
            hdc,
            info.hbm_color,
            0,
            height,
            bgra.as_mut_ptr().cast::<c_void>(),
            &raw mut bmi,
            0, // DIB_RGB_COLORS
        )
    };
    if lines == 0 {
        return None;
    }

    let has_alpha = bgra.chunks_exact(4).any(|px| px[3] != 0);
    if !has_alpha {
        if !info.hbm_mask.is_null() {
            let mut mask_bgra = vec![0u8; byte_len];
            // SAFETY: `mask_bgra` matches 32-bit `bmi`; GDI expands 1-bit mask to black/white pixels.
            let mask_lines = unsafe {
                GetDIBits(
                    hdc,
                    info.hbm_mask,
                    0,
                    height,
                    mask_bgra.as_mut_ptr().cast::<c_void>(),
                    &raw mut bmi,
                    0,
                )
            };
            if mask_lines > 0 {
                for (px, mpx) in bgra.chunks_exact_mut(4).zip(mask_bgra.chunks_exact(4)) {
                    px[3] = if mpx[0] == 0 { 255 } else { 0 };
                }
            } else {
                for px in bgra.chunks_exact_mut(4) {
                    px[3] = 255;
                }
            }
        } else {
            for px in bgra.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }
    }

    // Convert BGRA -> RGBA in place
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }

    let png_bytes = encode_rgba_png(width, height, &bgra);
    Some(format!(
        "data:image/png;base64,{}",
        encode_base64(&png_bytes)
    ))
}

#[cfg(not(target_os = "windows"))]
fn extract_exe_icon_png_data_uri(_exe_path: &Path) -> Option<String> {
    None
}

/// Minimal dependency-free RGBA PNG encoder using uncompressed zlib stored blocks.
/// Ideal for small 32x32–64x64 extracted executable icons (~16 KiB raw).
#[cfg(any(target_os = "windows", test))]
fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let row_bytes = (width as usize) * 4;
    let raw_len = (height as usize) * (row_bytes + 1);
    let mut raw = Vec::with_capacity(raw_len);
    for row in 0..(height as usize) {
        raw.push(0); // Filter type 0 (None)
        let start = row * row_bytes;
        raw.extend_from_slice(&rgba[start..start + row_bytes]);
    }

    // Zlib stream: CMF=0x78 (deflate, 32K window), FLG=0x01 (no dict, FCHECK valid: 0x7801 % 31 == 0)
    let mut zlib = Vec::with_capacity(raw.len() + 32);
    zlib.push(0x78);
    zlib.push(0x01);

    let mut pos = 0usize;
    while pos < raw.len() {
        let chunk_len = (raw.len() - pos).min(65535);
        let is_final = pos + chunk_len == raw.len();
        zlib.push(if is_final { 0x01 } else { 0x00 }); // BFINAL + BTYPE=00 (stored)
        let len_u16 = chunk_len as u16;
        zlib.extend_from_slice(&len_u16.to_le_bytes());
        zlib.extend_from_slice(&(!len_u16).to_le_bytes());
        zlib.extend_from_slice(&raw[pos..pos + chunk_len]);
        pos += chunk_len;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // RGBA
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &zlib);
    write_png_chunk(&mut png, b"IEND", &[]);
    png
}

#[cfg(any(target_os = "windows", test))]
fn write_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let mut crc = crc32_update(0xFFFF_FFFF, chunk_type);
    crc = crc32_update(crc, data);
    out.extend_from_slice(&(!crc).to_be_bytes());
}

#[cfg(any(target_os = "windows", test))]
fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

#[cfg(any(target_os = "windows", test))]
fn adler32(bytes: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for &b in bytes {
        s1 = (s1 + u32::from(b)) % MOD;
        s2 = (s2 + s1) % MOD;
    }
    (s2 << 16) | s1
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_local_steam_cache_jpeg_and_rejects_non_images() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("nekod_art_test_{nanos}"));
        let cache = root.join("appcache").join("librarycache");
        fs::create_dir_all(&cache).unwrap();

        // Valid minimal JPEG magic header
        fs::write(
            cache.join("367520_header.jpg"),
            [0xFF, 0xD8, 0xFF, 0xE0, 0x00],
        )
        .unwrap();

        let art = resolve_game_artwork_with_roots(
            None,
            Some("hollow-knight"),
            "steam",
            Some("367520"),
            root.to_string_lossy().as_ref(),
            None,
            std::slice::from_ref(&root),
        );
        assert!(
            art.header_data_uri
                .as_deref()
                .unwrap_or_default()
                .starts_with("data:image/jpeg;base64,")
        );
        assert!(art.thumbnail_data_uri.is_some());
        assert!(!art.has_custom_artwork);

        // Reject invalid non-numeric Steam AppID (path traversal defense)
        let bad = resolve_game_artwork_with_roots(
            None,
            None,
            "steam",
            Some("../evil"),
            root.to_string_lossy().as_ref(),
            None,
            std::slice::from_ref(&root),
        );
        assert!(bad.header_data_uri.is_none());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn custom_cover_cache_saves_overrides_and_removes_cleanly() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("nekod_custom_art_{nanos}"));
        let data_dir = tmp.join("appdata");
        let game_dir = tmp.join("game");
        fs::create_dir_all(&data_dir).unwrap();
        fs::create_dir_all(&game_dir).unwrap();

        let png = encode_rgba_png(
            2,
            2,
            &[
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 128,
            ],
        );
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        let src_img = tmp.join("my-cover.png");
        fs::write(&src_img, &png).unwrap();

        let saved = save_custom_game_artwork(&data_dir, "resistance-to-giantess", &src_img)
            .expect("valid PNG saves to AppData artwork cache");
        assert!(saved.has_custom_artwork);
        assert_eq!(saved.source_kind.as_deref(), Some("custom"));
        assert!(
            saved
                .thumbnail_data_uri
                .as_deref()
                .unwrap_or_default()
                .starts_with("data:image/png;base64,")
        );

        let resolved = resolve_game_artwork_with_roots(
            Some(&data_dir),
            Some("resistance-to-giantess"),
            "custom_path",
            None,
            game_dir.to_string_lossy().as_ref(),
            None,
            &[],
        );
        assert!(resolved.has_custom_artwork);
        assert_eq!(resolved.thumbnail_data_uri, saved.thumbnail_data_uri);

        // Reject invalid non-image files
        let bad_file = tmp.join("not-image.txt");
        fs::write(&bad_file, b"hello world").unwrap();
        assert!(save_custom_game_artwork(&data_dir, "resistance-to-giantess", &bad_file).is_err());

        assert!(remove_custom_game_artwork(&data_dir, "resistance-to-giantess").unwrap());
        let after_clear = resolve_game_artwork_with_roots(
            Some(&data_dir),
            Some("resistance-to-giantess"),
            "custom_path",
            None,
            game_dir.to_string_lossy().as_ref(),
            None,
            &[],
        );
        assert!(!after_clear.has_custom_artwork);
        assert!(after_clear.thumbnail_data_uri.is_none());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn extracts_windows_exe_icon_as_valid_png_data_uri() {
        let notepad = PathBuf::from(r"C:\Windows\System32\notepad.exe");
        if notepad.is_file() {
            let uri = extract_exe_icon_png_data_uri(&notepad)
                .expect("notepad.exe should yield an embedded PNG icon");
            assert!(uri.starts_with("data:image/png;base64,"));
            assert!(uri.len() > 200);
        }
    }
}
