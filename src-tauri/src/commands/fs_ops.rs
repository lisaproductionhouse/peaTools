// fs_ops.rs — thay thế phần code web cũ phải né giới hạn trình duyệt
// (showDirectoryPicker, FileSystemDirectoryHandle, createWritable...).
// Ở đây có toàn quyền đọc/ghi file thật, không cần xin phép theo từng
// thư mục như FSA, và quét đệ quy nhanh hơn nhiều so với JS khi thư mục
// có hàng nghìn file (ảnh cưới/sự kiện).
//
// NGUYÊN TẮC: mọi thao tác trên NHIỀU file phải bỏ qua lỗi của TỪNG file
// và tiếp tục — giống hệt bản web cũ (mỗi file có try/catch riêng, gom lỗi
// vào 1 mảng `errors` rồi vẫn xử lý tiếp phần còn lại). Không dùng `?` để
// 1 file lỗi (bị khoá, quyền, đường dẫn quá dài trên Windows...) làm hỏng
// toàn bộ thao tác hàng nghìn file còn lại.

use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ScannedFile {
    path: String,
    name: String,
    size: u64,
    mtime: u128,
    is_dir: bool,
}

/// Kết quả 1 thao tác hàng loạt — số file thành công + danh sách lỗi từng
/// file (không phải all-or-nothing). Phía TypeScript hiển thị `errors`
/// giống hệt cách bản web cũ từng làm ở handleDelete.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchResult {
    succeeded: usize,
    errors: Vec<String>,
}

fn scan_recursive(dir: &Path, out: &mut Vec<ScannedFile>) {
    let read_dir = match fs::read_dir(dir) {
        Ok(rd) => rd,
        // Không đọc được thư mục này (quyền truy cập, đường dẫn quá dài...)
        // — bỏ qua, không làm hỏng cả lần quét (giống try/catch bản web cũ).
        Err(_) => return,
    };

    for entry in read_dir {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = entry.path();
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis())
            .unwrap_or(0);

        out.push(ScannedFile {
            path: path.to_string_lossy().to_string(),
            name: entry.file_name().to_string_lossy().to_string(),
            size: if meta.is_dir() { 0 } else { meta.len() },
            mtime,
            is_dir: meta.is_dir(),
        });

        if meta.is_dir() {
            scan_recursive(&path, out);
        }
    }
}

/// Quét đệ quy 1 thư mục — thay cho vòng lặp `for await (const [name, handle]
/// of dirHandle.entries())` + đệ quy calcDirSize() ở TabOptimize/TabClean
/// bản web cũ. Trả về danh sách PHẲNG toàn bộ file+thư mục con; phía
/// TypeScript (fsAdapter.scanDirectory) tự lọc/gộp theo đúng logic cũ
/// (đuôi file, sidecar...) — không đổi logic đó, chỉ đổi nguồn dữ liệu.
/// 1 thư mục con lỗi (quyền truy cập...) chỉ bị bỏ qua, không làm hỏng
/// toàn bộ kết quả quét.
#[tauri::command]
pub fn scan_directory(root_path: String) -> Vec<ScannedFile> {
    let mut out = Vec::new();
    scan_recursive(Path::new(&root_path), &mut out);
    out
}

/// Copy đệ quy cả 1 thư mục (dùng khi item trong Optimize là 1 thư mục con
/// được chọn nguyên khối, không phải file lẻ).
fn copy_dir_recursive(src: &Path, dest: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let target = dest.join(entry.file_name());
        if entry.metadata()?.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else {
            fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

/// Copy 1 danh sách file HOẶC thư mục (theo đường dẫn đầy đủ) vào 1 thư mục
/// đích, tạo thư mục đích nếu chưa có. Khả năng MỚI so với bản web (bản
/// web chỉ copy được TÊN vào clipboard vì không ghi tuỳ ý ra ổ đĩa được).
/// Optimize cho chọn cả nguyên 1 thư mục con (không chỉ file lẻ) nên ở đây
/// phải tự nhận diện và copy đệ quy nếu nguồn là thư mục — copy() thường
/// chỉ copy được file. File/thư mục nào lỗi chỉ ghi vào `errors`, không
/// làm dừng việc copy các mục còn lại.
#[tauri::command]
pub fn copy_files(paths: Vec<String>, dest_dir: String) -> Result<BatchResult, String> {
    let dest = Path::new(&dest_dir);
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;

    let mut succeeded = 0;
    let mut errors = Vec::new();
    for p in paths {
        let src = Path::new(&p);
        match src.file_name() {
            Some(name) => {
                let target: PathBuf = dest.join(name);
                let is_dir = src.metadata().map(|m| m.is_dir()).unwrap_or(false);
                let result = if is_dir {
                    copy_dir_recursive(src, &target)
                } else {
                    fs::copy(src, &target).map(|_| ())
                };
                match result {
                    Ok(_) => succeeded += 1,
                    Err(e) => errors.push(format!("{}: {}", p, e)),
                }
            }
            None => errors.push(format!("{}: đường dẫn không hợp lệ", p)),
        }
    }
    Ok(BatchResult { succeeded, errors })
}

/// Đổi tên 1 file trong CÙNG thư mục — dùng khi dọn file trùng (TabClean,
/// chế độ DUPLICATE) cần bỏ hậu tố thừa khỏi tên file được giữ lại. Chỉ 1
/// file nên vẫn all-or-nothing là đúng (không cần BatchResult ở đây).
#[tauri::command]
pub fn rename_file(from: String, to: String) -> Result<(), String> {
    fs::rename(Path::new(&from), Path::new(&to)).map_err(|e| e.to_string())
}

/// Chuyển 1 danh sách file vào 1 thư mục con "chờ xoá" (mặc định
/// "To_Delete", khớp đúng tên bản web đã nhắc tới) nằm ngay trong thư mục
/// cha của file đầu tiên — giữ ĐÚNG hành vi an toàn bản web đã có ở
/// TabClean (dùng createWritable để "xoá" bằng cách di chuyển, không xoá
/// thẳng, để còn đường hoàn tác). File nào lỗi chỉ ghi vào `errors`, không
/// làm dừng việc dời các file còn lại — giống đúng vòng lặp try/catch bản
/// web cũ (for (const f of found) { try {...} catch { errors.push(...) } }).
#[tauri::command]
pub fn move_files_to_folder(paths: Vec<String>, folder_name: String) -> Result<BatchResult, String> {
    if paths.is_empty() {
        return Ok(BatchResult { succeeded: 0, errors: vec![] });
    }
    let first_parent = Path::new(&paths[0])
        .parent()
        .ok_or("Không xác định được thư mục cha của file đầu tiên")?
        .to_path_buf();
    let target_dir = first_parent.join(&folder_name);
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;

    let mut succeeded = 0;
    let mut errors = Vec::new();
    for p in paths {
        let src = Path::new(&p);
        match src.file_name() {
            Some(name) => {
                let target = target_dir.join(name);
                match fs::rename(src, &target) {
                    Ok(_) => succeeded += 1,
                    Err(e) => errors.push(format!("{}: {}", p, e)),
                }
            }
            None => errors.push(format!("{}: đường dẫn không hợp lệ", p)),
        }
    }
    Ok(BatchResult { succeeded, errors })
}
