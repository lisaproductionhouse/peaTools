//! Nhúng vào file `.exe` trên Windows: biểu tượng (Explorer, thanh tác vụ, Alt+Tab, thanh tiêu đề) và thông tin
//! phiên bản (thẻ Details của Properties, Task Manager). Manifest (DPI, common controls) do GPUI nhúng sẵn nên
//! không nhúng thêm (trùng tài nguyên sẽ lỗi liên kết).
//!
//! Cần `rc.exe` (đi kèm Windows SDK của Visual Studio Build Tools, vốn đã cần để build GPUI); thiếu thì vẫn build
//! được nhưng `.exe` không có biểu tượng và `cargo` in cảnh báo.

use std::{env, fs, path::PathBuf};

use embed_resource::CompilationResult;

const NAME: &str = "PeaTools";

fn main() {
    for file in ["build.rs", "assets/PeaTools.ico"] {
        println!("cargo:rerun-if-changed={file}");
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let version = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
    // File .rc chỉ cần tên ngắn (OUT_DIR nằm trong đường dẫn include của `rc.exe`), tránh đường dẫn có dấu.
    fs::copy(
        manifest_dir.join("assets/PeaTools.ico"),
        out_dir.join("PeaTools.ico"),
    )
    .expect("PeaTools.ico");
    let rc = out_dir.join("peatools.rc");
    fs::write(&rc, resource_script(&version)).expect("không ghi được peatools.rc");
    let why = match embed_resource::compile(&rc, embed_resource::NONE) {
        CompilationResult::Ok | CompilationResult::NotWindows => return,
        CompilationResult::NotAttempted(why) | CompilationResult::Failed(why) => why,
    };
    let why = why.lines().next().unwrap_or_default();
    println!("cargo:warning={NAME}: không nhúng được biểu tượng vào .exe: {why}");
}

/// Số phiên bản dạng "0,0,1,0" cho `FILEVERSION` / `PRODUCTVERSION` (phần như `-beta` bị bỏ).
fn numeric_version(version: &str) -> String {
    let mut parts: Vec<u32> = version
        .split(['.', '-', '+'])
        .take(3)
        .map(|part| {
            let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().unwrap_or(0)
        })
        .collect();
    parts.resize(4, 0);
    parts
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// GPUI nạp biểu tượng tài nguyên số 1 cho cửa sổ.
fn resource_script(version: &str) -> String {
    let numeric = numeric_version(version);
    format!(
        r#"1 ICON "PeaTools.ico"

1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "FileDescription", "{NAME}"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "{NAME}"
            VALUE "OriginalFilename", "{NAME}.exe"
            VALUE "ProductName", "{NAME}"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#
    )
}
