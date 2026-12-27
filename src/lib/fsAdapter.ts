/**
 * fsAdapter.ts — thay thế lớp truy cập file dựa trên File System Access
 * API (showDirectoryPicker/webkitdirectory, chỉ chạy đầy đủ trên trình
 * duyệt gốc Chromium) bằng lệnh gọi Tauri — luôn có quyền đọc/ghi file
 * gốc, không cần xin quyền lại theo từng thư mục, chạy như nhau trên mọi
 * máy Windows dùng app.
 *
 * Đây LÀ nơi thay đổi thật khi chuyển ToolsPage.tsx từ web sang desktop.
 * Toàn bộ thuật toán (runKnapsack, runSequential, bcd(), parseXMLMeta(),
 * so khớp mờ ở Filter) giữ nguyên không đổi — chỉ đổi NGUỒN dữ liệu file
 * mà các thuật toán đó nhận vào.
 */

import { open } from "@tauri-apps/plugin-dialog";
import { readFile as tauriReadFile } from "@tauri-apps/plugin-fs";
import { invoke } from "@tauri-apps/api/core";

export interface ScannedFile {
  path: string; // đường dẫn đầy đủ trên máy — dùng để gọi copy/move sau này
  name: string;
  size: number;
  mtime: number; // epoch ms
  isDir: boolean;
}

/** Kết quả 1 thao tác hàng loạt (copy/move) — không phải all-or-nothing:
 *  1 file lỗi chỉ được ghi vào `errors`, các file còn lại vẫn xử lý tiếp. */
export interface BatchResult {
  succeeded: number;
  errors: string[];
}

/** Mở hộp thoại chọn 1 thư mục — thay cho showDirectoryPicker(). */
export async function pickDirectory(): Promise<string | null> {
  const result = await open({ directory: true, multiple: false });
  return typeof result === "string" ? result : null;
}

/** Mở hộp thoại chọn nhiều file — thay cho <input type="file" multiple>. */
export async function pickFiles(filters?: { name: string; extensions: string[] }[]): Promise<string[]> {
  const result = await open({ directory: false, multiple: true, filters });
  if (!result) return [];
  return Array.isArray(result) ? result : [result];
}

/**
 * Quét đệ quy 1 thư mục, trả về danh sách file phẳng — thay cho việc tự
 * đệ quy qua FileSystemDirectoryHandle.entries() ở code web cũ. Đệ quy
 * chạy ở phía Rust (xem src-tauri/src/commands/fs_ops.rs) — nhanh hơn
 * nhiều so với JS khi thư mục có hàng nghìn file (ảnh cưới/sự kiện).
 */
export async function scanDirectory(rootPath: string): Promise<ScannedFile[]> {
  return invoke<ScannedFile[]>("scan_directory", { rootPath });
}

/**
 * Đọc toàn bộ nội dung 1 file dạng byte — thay cho File.arrayBuffer()/
 * File.slice() ở code web cũ (dùng trong bcd()/parseXMLMeta() ở tab NLE).
 * Logic đọc byte (BCD, XML) giữ nguyên không đổi — chỉ đổi nguồn byte từ
 * "File object của trình duyệt" sang "đọc thẳng theo đường dẫn qua Tauri".
 */
export async function readFileBytes(path: string): Promise<Uint8Array> {
  return tauriReadFile(path);
}

/** Copy 1 danh sách file (theo path) vào 1 thư mục đích — tạo thư mục đích
 *  nếu chưa có. Dùng cho hành động "Sao chép file đã chọn" ở tab Optimize —
 *  bản web hiện chỉ copy được TÊN file vào clipboard vì không ghi được ra
 *  ổ đĩa tuỳ ý; đây là khả năng MỚI mà bản desktop có thêm. Trả về số file
 *  thành công + lỗi từng file — 1 file bị khoá (đang mở trong Lightroom...)
 *  không làm hỏng việc copy các file còn lại. */
export async function copyFilesTo(paths: string[], destDir: string): Promise<BatchResult> {
  return invoke<BatchResult>("copy_files", { paths, destDir });
}

/** Chuyển 1 danh sách file (theo path) vào 1 thư mục con "chờ xoá" ngay
 *  trong thư mục cha của chúng, thay vì xoá thẳng — giữ đúng hành vi an
 *  toàn bản web đã có (createWritable để "xoá" bằng cách move, không xoá
 *  thẳng). Trả về số file thành công + lỗi từng file. */
export async function moveFilesToFolder(paths: string[], folderName: string): Promise<BatchResult> {
  return invoke<BatchResult>("move_files_to_folder", { paths, folderName });
}

/** Đổi tên 1 file trong cùng thư mục — dùng ở TabClean (chế độ trùng lặp)
 *  để bỏ hậu tố thừa khỏi tên file được giữ lại; thay cho việc đọc byte rồi
 *  ghi ra tên mới qua createWritable ở code web cũ. */
export async function renameFile(from: string, to: string): Promise<void> {
  await invoke("rename_file", { from, to });
}

/** Luôn true trong Tauri — không còn nhánh "trình duyệt không hỗ trợ" như
 *  code web cũ (hasFSA check + fallback webkitdirectory + tải .zip). Giữ
 *  hằng số này lại chỉ để nơi gọi cũ (nếu còn sót) không cần đổi tên biến. */
export const hasNativeFs = true;
