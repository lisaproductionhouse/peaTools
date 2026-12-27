// ToolsPage.tsx — PeaMark peamark Tools
// Tích hợp NLE Convert (FCP7→CapCut / CapCut→FCP7) với Nested Routes
// API: https://peamark.com/app-api | DB: klanhng08et_peamark

import { useState, useRef, useCallback, useEffect, useMemo, memo } from "react";
import { useNavigate, useLocation } from "react-router-dom";
import {
  Filter, RefreshCw, Film, Trash2, Package,
  FolderOpen, UploadCloud, ChevronRight, Plus, X,
  FileText, ScanLine, Cpu, MoveRight, AlertTriangle,
  CheckSquare, AlignJustify, Layers, Download, ChevronDown,
  ArrowLeftRight, Play, Loader2, CheckCircle2, XCircle,
  ScrollText, Link2, Eye, Highlighter, Eraser,
} from "lucide-react";
import AppHeader from "../components/AppHeader";
import { useAuth } from "../context/AuthContext";
import { useI18n } from "../context/I18nContext";
import "../styles/tools.css";
import "../styles/desktop-overrides.css";
import { pickDirectory, scanDirectory, copyFilesTo, moveFilesToFolder, renameFile } from "../lib/fsAdapter";
import { fetch } from "@tauri-apps/plugin-http";
// QUAN TRỌNG: dòng import fetch ở trên "che" luôn fetch() toàn cục của
// trình duyệt cho CẢ file này. Lý do bắt buộc phải có: ở bản web, trang
// này và app-api cùng chung domain (peamark.com) nên gọi fetch() thẳng
// không có vấn đề gì (same-origin). Trong app Tauri, giao diện chạy từ
// 1 origin nội bộ khác hẳn (vd tauri://localhost) — gọi fetch() tới
// https://peamark.com sẽ là cross-origin THẬT, và nếu server peamark.com
// không chủ động bật CORS cho origin này (gần như chắc chắn là chưa, vì
// server chưa từng cần việc đó), mọi request (login, trừ credit, LR→C1,
// kiểm tra bản cập nhật...) sẽ bị chính trình duyệt/webview chặn — im
// lặng, không phải lỗi server. fetch() của @tauri-apps/plugin-http chạy
// việc gọi mạng THẬT SỰ bên phía Rust (không phải trong webview), nên
// không có khái niệm "same-origin" để mà chặn — đây là cách chính thức
// Tauri khuyến nghị để gọi API ngoài. Cùng lý do này cũng giải quyết luôn
// việc tải Google Docs ở Peacue mà code cũ đã tự đoán trước là "trình
// duyệt có thể chặn (CORS)" — xem hàm import từ Google Docs bên dưới.
// GHI CHÚ VỀ CÁC CHỖ CÒN DÙNG webkitdirectory (Dropzone dùng chung, và tab
// NLE ở dưới): Tauri trên Windows dùng WebView2 — vốn CŨNG chạy trên lõi
// Chromium — nên webkitdirectory/showDirectoryPicker RẤT CÓ THỂ vẫn chạy
// được y nguyên không cần đổi gì (khác Optimize/Clean, nơi đã chắc chắn
// cần đổi vì có thao tác ghi/xoá file thật). Nên THỬ chạy nguyên bản trước;
// nếu gặp lỗi hoặc muốn nhất quán 1 cách truy cập file duy nhất trong toàn
// app, áp dụng đúng pattern đã dùng ở Optimize/Clean: thay bằng
// fsAdapter.pickDirectory() + fsAdapter.scanDirectory().
// ĐÃ ĐỔI so với bản web:
//  - AppHeader: trỏ sang bản rút gọn ở components/AppHeader.tsx (bản thật
//    thuộc web app lớn, có mục điều hướng không hợp app desktop độc lập).
//  - tools.css: bỏ tiền tố "modules/" (đã đặt phẳng trong styles/ ở đây).
//  - fsAdapter: lớp thay thế cho File System Access API — xem chi tiết
//    trong src/lib/fsAdapter.ts và các chỗ dùng ở TabOptimize/TabClean.

/* ─── Constants ─────────────────────────────────────────────── */
// Sử dụng cùng PHP API base với web chính (php-api/)



// ĐÃ ĐỔI: bản web dùng "/app-api" lúc dev để nhờ proxy của Vite né CORS,
// còn bản thật dùng domain đầy đủ. Trong Tauri, fetch() đã được thay bằng
// bản của @tauri-apps/plugin-http (xem ghi chú ở import phía trên) — lệnh
// gọi mạng chạy thật bên Rust, không qua webview, nên KHÔNG CÒN khái niệm
// "cùng origin với Vite dev server" để mà cần né CORS bằng proxy nữa, và
// quan trọng hơn: 1 URL tương đối như "/app-api/..." không tự resolve
// được khi gọi từ phía Rust (không có "trang hiện tại" để làm gốc). Vì
// vậy ở đây LUÔN dùng domain đầy đủ, bỏ hẳn nhánh dev — cả lúc `tauri dev`
// lẫn bản đóng gói đều gọi thẳng server thật, không cần cấu hình proxy gì
// thêm trong vite.config.ts.
const APP_API_BASE = "https://peamark.com/app-api";

/* ─── Types ─────────────────────────────────────────────────── */
type TabId = "peacue" | "filter" | "lr_c1" | "nle" | "clean" | "optimize";

/** NLE sub-tool slug — maps to URL segment */
type NleSlug = "fcp7-to-capcut" | "capcut-to-fcp7";

interface NleTool {
  slug: NleSlug;
  labelVI: string;
  labelEN: string;
  srcLabel: string;
  dstLabel: string;
  color: string; // accent hex
  cost: number;  // gold per conversion
}

const NLE_TOOLS: NleTool[] = [
  {
    slug: "capcut-to-fcp7",
    labelVI: "CapCut → FCP7 / Premiere",
    labelEN: "CapCut → FCP7 / Premiere",
    srcLabel: "CapCut Project",
    dstLabel: "XML (FCP7 / Premiere)",
    color: "#ef4444",
    cost: 5,
  },
  {
    slug: "fcp7-to-capcut",
    labelVI: "FCP7 / Premiere → CapCut",
    labelEN: "FCP7 / Premiere → CapCut",
    srcLabel: "XML (FCP7 / Premiere)",
    dstLabel: "CapCut Project",
    color: "#3b82f6",
    cost: 5,
  },
];

interface Tab {
  id: TabId;
  icon: React.ReactNode;
  labelVI: string;
  labelEN: string;
  /** path segment under /tools/ — undefined means no route change */
  route?: string;
  /** Gold cost shown as badge. null = NLE (shown on sub-tabs). 0 = free (no badge). */
  cost?: number | null;
}

const TABS: Tab[] = [
  { id: "peacue",   icon: <ScrollText size={15} />,  labelVI: "Peacue",      labelEN: "Peacue",       route: "peacue",   cost: 0    },
  { id: "nle",      icon: <Film size={15} />,        labelVI: "NLE Convert", labelEN: "NLE Convert",  route: "nle",      cost: null },
  { id: "lr_c1",    icon: <RefreshCw size={15} />,  labelVI: "LR → C1",     labelEN: "LR → C1",      route: "lr-c1",    cost: 1    },
  { id: "filter",    icon: <Filter size={15} />,    labelVI: "Lọc File",    labelEN: "File Filter",  route: "filter",   cost: 0    },
  { id: "clean",    icon: <Trash2 size={15} />,      labelVI: "Dọn Dẹp",    labelEN: "Clean Up",     route: "clean",    cost: 0    },
  { id: "optimize", icon: <Package size={15} />,     labelVI: "Dung lượng", labelEN: "Storage Opt",  route: "optimize", cost: 0    },
];

// 1. Khai báo Interface định nghĩa các Props cần truyền vào
interface ProjectInfoPanelProps {
  projectName: string;
  setProjectName: (val: string) => void;
  durationText: string; // Chuỗi hiển thị thời lượng (Ví dụ: "00:02:15:00" hoặc "—")
  fps: string;
  setFps: (val: string) => void;
  tcMode: string;
  setTcMode: (val: string) => void;
  selectedRatio: string;
  setSelectedRatio: (val: any) => void;
  resWidth: string;
  setResWidth: (val: string) => void;
  resHeight: string;
  setResHeight: (val: string) => void;
}

// 2. Component giao diện chuẩn hóa 100% cho cả 2 tab
const ProjectInfoPanel: React.FC<ProjectInfoPanelProps> = ({
  projectName,
  setProjectName,
  durationText,
  fps,
  setFps,
  tcMode,
  setTcMode,
  selectedRatio,
  setSelectedRatio,
  resWidth,
  setResWidth,
  resHeight,
  setResHeight,
}) => {
  return (
    <div className="d-flex flex-col gap-2">
      {/* Hàng 1: Tên project + Thời lượng (Read-only) */}
      <div className="d-flex flex-wrap items-end gap-3">
        <div className="d-flex flex-col gap-1 flex-1">
          <label className="label uppercase tracking-wide">
            Tên project
          </label>
          <input
            type="text"
            className="input input--sm"
            placeholder="Timeline..."
            value={projectName}
            onChange={e => setProjectName(e.target.value)}
          />
        </div>

        <div className="d-flex flex-col gap-1 flex-1">
          <label className="label uppercase tracking-wide">
            Thời lượng
          </label>
          <input
            type="text"
            className="input input--sm cursor-not-allowed text-muted bg-secondary"
            placeholder="—"
            value={durationText || "—"}
            readOnly
          />
        </div>
      </div>

      {/* Hàng 2: FPS, Drop Frame, Ratio preset, W × H */}
      <div className="d-flex flex-wrap items-end gap-3">
        {/* FPS */}
        <div className="d-flex flex-col gap-1">
          <label className="label uppercase tracking-wide">FPS</label>
          <select className="select select--sm w-auto" style={{ minWidth: "var(--spacing-16)" }} value={fps} onChange={e => setFps(e.target.value)}>
            {FPS_LIST.map(f => <option key={f}>{f}</option>)}
          </select>
        </div>

        {/* Drop Frame */}
        <div className="d-flex flex-col gap-1">
          <label className="label uppercase tracking-wide">NDF/DF</label>
          <select className="select select--sm w-auto" style={{ minWidth: "var(--spacing-16)" }} value={tcMode} onChange={e => setTcMode(e.target.value)}>
            <option value="NDF">NDF</option>
            <option value="DF">DF</option>
          </select>
        </div>

        {/* Ratio */}
        <div className="d-flex flex-col gap-1">
          <label className="label uppercase tracking-wide">Ratio</label>
          <select
            className="select select--sm w-auto"
            style={{ minWidth: "var(--spacing-16)" }}
            value={selectedRatio}
            onChange={e => {
              const r = e.target.value as RatioOption;
              setSelectedRatio(r);
              if (r !== "Custom") {
                const first = RESOLUTION_BY_RATIO[r][0];
                setResWidth(String(first.w));
                setResHeight(String(first.h));
              } else {
                setResWidth(""); setResHeight("");
              }
            }}
          >
            {RATIO_OPTIONS.map(r => <option key={r} value={r}>{r}</option>)}
          </select>
        </div>

        {/* W × H */}
        <div className="d-flex flex-col gap-1">
          <label className="label uppercase tracking-wide">W × H</label>
          {selectedRatio === "Custom" ? (
            <div className="d-flex items-center gap-1">
              <input type="number" min={1} step={1} className="input input--sm limit-input"
                placeholder="W"
                value={resWidth} onChange={e => setResWidth(e.target.value)} />
              <span className="text-muted font-bold text-xs">×</span>
              <input type="number" min={1} step={1} className="input input--sm limit-input"
                placeholder="H"
                value={resHeight} onChange={e => setResHeight(e.target.value)} />
            </div>
          ) : (
            <select
              className="select select--sm w-auto"
              value={resWidth && resHeight ? `${resWidth}x${resHeight}` : ""}
              onChange={e => {
                const preset = RESOLUTION_BY_RATIO[selectedRatio as Exclude<RatioOption, "Custom">]?.find(
                  r => `${r.w}x${r.h}` === e.target.value
                );
                if (preset) { setResWidth(String(preset.w)); setResHeight(String(preset.h)); }
              }}
            >
              {RESOLUTION_BY_RATIO[selectedRatio as Exclude<RatioOption, "Custom">]?.map(r => (
                <option key={`${r.w}x${r.h}`} value={`${r.w}x${r.h}`}>{r.label}</option>
              ))}
            </select>
          )}
        </div>
      </div>
    </div>
  );
};

/* ─── API helpers ────────────────────────────────────────────── */

/**
 * Lấy JWT token của web chính (lưu dưới key "app_token").
 * Trả về chuỗi rỗng nếu chưa đăng nhập.
 */
function getJwtToken(): string {
  return localStorage.getItem("app_token") || "";
}

/**
 * Gọi app-api (app-api/ cũ) với JWT Bearer token của web chính.
 * PHP backend nhận header Authorization: Bearer <jwt> thay vì auth_token trong FormData.
 */
async function apiRequest<T = unknown>(
  endpoint: string,
  body: FormData
): Promise<{ ok: true; data: T } | { ok: false; message: string }> {
  try {
    const token = getJwtToken();
    const res = await fetch(`${APP_API_BASE}/${endpoint}`, {
      method: "POST",
      headers: token ? { Authorization: `Bearer ${token}` } : {},
      body,
    });
    const ct = res.headers.get("content-type") || "";
    if (!ct.includes("application/json")) {
      const txt = await res.text();
      console.error("Non-JSON response:", txt);
      return { ok: false, message: "Server lỗi nội bộ. Kiểm tra F12 → Network." };
    }
    const data = await res.json();
    if (data.status === "success") return { ok: true, data };
    return { ok: false, message: data.message || "Lỗi không xác định" };
  } catch (e: unknown) {
    return { ok: false, message: (e as Error).message };
  }
}

async function logUsage(toolName: string, details: unknown, goldDeducted = 0, coinDeducted = 0) {
  const token = getJwtToken();
  if (!token) return;
  const fd = new FormData();
  fd.append("tool_name", toolName);
  fd.append("details", JSON.stringify(details));
  fd.append("gold_deducted", String(goldDeducted));
  fd.append("coin_deducted", String(coinDeducted));
  fetch(`${APP_API_BASE}/log_usage.php`, {
    method: "POST",
    headers: { Authorization: `Bearer ${token}` },
    body: fd,
  }).catch(() => {});
}

/* ─── Timecode extractor (port from nleconvert.html) ────────── */
const TAIL_BYTES = 2 * 1024 * 1024;

function bcd(raw: string): string | null {
  if (!raw || raw.length < 8) return null;
  const ff = raw.substring(0, 2);
  const ss = raw.substring(2, 4);
  const mm = raw.substring(4, 6);
  const hh = raw.substring(6, 8);
  return `${hh}:${mm}:${ss}:${ff}`;
}

function parseXMLMeta(text: string, meta: Record<string, string | null>) {
  function attr(tag: string, attrName: string) {
    const re = new RegExp(`<${tag}[^>]*\\s${attrName}=["']([^"']+)["']`, "i");
    const m = re.exec(text);
    return m ? m[1] : null;
  }
  function attrInTag(fullTag: string, attrName: string) {
    const re = new RegExp(`${attrName}=["']([^"']+)["']`);
    const m = re.exec(fullTag);
    return m ? m[1] : null;
  }
  meta.duration_frames = attr("Duration", "value");
  meta.tcFps = attr("LtcChangeTable", "tcFps");
  const tcRe = /<LtcChange[^>]*>/g;
  let tcMatch;
  let tcStart: string | null = null;
  while ((tcMatch = tcRe.exec(text)) !== null) {
    const tag = tcMatch[0];
    const status = attrInTag(tag, "status");
    const val = attrInTag(tag, "value");
    if (val) {
      const decoded = bcd(val);
      if (status === "increment" && !tcStart) tcStart = decoded;
    }
  }
  meta.tc_start = tcStart;
  meta.formatFps = attr("VideoFrame", "formatFps");
}

async function walkUuid(file: File, meta: Record<string, string | null>) {
  let offset = 0;
  let iter = 0;
  while (offset < Math.min(file.size, 50 * 1024 * 1024) && iter++ < 2000) {
    if (offset + 8 > file.size) break;
    const hdr = await file.slice(offset, offset + 8).arrayBuffer();
    const dv = new DataView(hdr);
    let sz = dv.getUint32(0);
    const type = String.fromCharCode(...new Uint8Array(hdr, 4, 4));
    let hLen = 8;
    if (sz === 1) {
      const ext = await file.slice(offset + 8, offset + 16).arrayBuffer();
      const ev = new DataView(ext);
      sz = ev.getUint32(0) * 4294967296 + ev.getUint32(4);
      hLen = 16;
    } else if (sz === 0) {
      sz = file.size - offset;
    }
    if (sz < hLen) break;
    if (type === "uuid") {
      const cap = Math.min(sz - hLen, 1024 * 1024);
      const buf = await file.slice(offset + hLen, offset + hLen + cap).arrayBuffer();
      const txt = new TextDecoder("utf-8", { fatal: false }).decode(buf);
      if (txt.includes("NonRealTimeMeta")) {
        parseXMLMeta(txt, meta);
        return;
      }
      offset += sz;
    } else if ("moov trak mdia minf stbl udta meta".includes(type)) {
      offset += hLen;
    } else {
      offset += sz;
    }
  }
}

async function extractMeta(file: File): Promise<Record<string, string | null>> {
  const meta: Record<string, string | null> = { file: file.name };
  const tailStart = Math.max(0, file.size - TAIL_BYTES);
  const buf = await file.slice(tailStart, file.size).arrayBuffer();
  const text = new TextDecoder("utf-8", { fatal: false }).decode(buf);
  if (text.includes("NonRealTimeMeta")) {
    parseXMLMeta(text, meta);
  } else {
    await walkUuid(file, meta);
  }
  return meta;
}

function saveAs(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
}

/* ─── Peacue (Máy nhắc chữ / Teleprompter) — localStorage layer ───────────
   Không giống các tab khác (gọi PHP API), Peacue bản web lưu toàn bộ dữ liệu
   văn bản NGAY TRÊN TRÌNH DUYỆT (localStorage) — không cần server lưu trữ lâu
   dài. Khi bấm "Xem", teleprompter.html tĩnh (cùng origin) được mở ở tab mới
   với ?source=local&id=..., rồi tự đọc lại đúng key bên dưới từ localStorage.
   ⚠️ PEACUE_STORAGE_KEY phải khớp với khoá mà teleprompter.js đọc — xem hàm
   loadPeacueLocalDoc() trong teleprompter.js. */
const PEACUE_STORAGE_KEY = "peacue_docs";

// Nơi các file tĩnh Peacue (index.html/teleprompter.html/remote.html/teleprompter.js/…)
// được host. Chỉnh lại nếu thư mục Peacue nằm ở vị trí khác trên server của bạn —
// mirror đúng cách APP_API_BASE đã làm phía trên cho app-api.
// ĐÃ ĐỔI cùng lý do với APP_API_BASE ở trên: đây là URL cho window.open()
// (mở trình duyệt ngoài xem bản teleprompter) — trong Tauri, 1 URL tương
// đối không có "trang hiện tại" để resolve, nên bỏ luôn nhánh dev.
const PEACUE_BASE = "https://peamark.com/peacue";

type PeacueSource = "link" | "file" | "paste";

interface PeacueDoc {
  id: string;
  title: string;
  source: PeacueSource;
  url: string;       // link Google Doc gốc (chỉ có với source === "link")
  content: string;   // toàn bộ nội dung văn bản dùng cho máy nhắc chữ
  createdAt: number; // Date.now()
  size: number;      // KB, làm tròn 2 chữ số thập phân
}

/** Đọc danh sách văn bản đã lưu — không bao giờ throw (Safari Private Browsing
 *  ném SecurityError khi đụng tới localStorage, JSON hỏng cũng cần được bọc). */
function peacueLoadDocs(): PeacueDoc[] {
  try {
    const raw = localStorage.getItem(PEACUE_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

/** Ghi danh sách văn bản. Trả về false nếu localStorage đầy hoặc bị chặn,
 *  để UI báo lỗi thay vì âm thầm mất dữ liệu vừa nhập. */
function peacueSaveDocs(docs: PeacueDoc[]): boolean {
  try {
    localStorage.setItem(PEACUE_STORAGE_KEY, JSON.stringify(docs));
    return true;
  } catch {
    return false;
  }
}

/** Lấy dòng đầu tiên có chữ làm tiêu đề hiển thị (mirror logic trong api.php gốc). */
function peacueExtractTitle(content: string): string {
  const lines = content.split("\n");
  for (const line of lines) {
    const clean = line.trim();
    if (clean !== "") {
      return clean.length > 80 ? clean.slice(0, 80) + "..." : clean;
    }
  }
  return "Văn bản không có tiêu đề rõ ràng";
}

/** Dung lượng nội dung tính theo KB (UTF-8 byte length), làm tròn 2 số lẻ. */
function peacueContentSizeKB(content: string): number {
  const bytes = new TextEncoder().encode(content).length;
  return Math.round((bytes / 1024) * 100) / 100;
}

function peacueFormatDate(ts: number): string {
  const d = new Date(ts);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getDate())}/${pad(d.getMonth() + 1)}/${d.getFullYear()} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/** Trích ID Google Doc từ URL rồi tải nội dung dạng .txt trực tiếp từ trình duyệt.
 *  LƯU Ý: bản gốc (api.php) dùng cURL phía server để né CORS/user-agent; ở đây
 *  gọi thẳng từ client nên MỘT SỐ Google Doc có thể bị trình duyệt chặn CORS —
 *  khi đó người dùng nên dùng phương án "Dán nội dung trực tiếp" thay thế. */
async function peacueFetchGoogleDoc(url: string): Promise<string> {
  const match = url.match(/document\/d\/([a-zA-Z0-9-_]+)/);
  if (!match || !match[1]) {
    throw new Error("Đường dẫn Google Doc không hợp lệ.");
  }
  const exportUrl = `https://docs.google.com/document/d/${match[1]}/export?format=txt`;
  let res: Response;
  try {
    res = await fetch(exportUrl);
  } catch {
    throw new Error('Không thể kết nối tới Google Docs — trình duyệt có thể đã chặn yêu cầu (CORS). Hãy thử phương án "Dán nội dung trực tiếp" thay thế.');
  }
  if (!res.ok) {
    throw new Error(`Lấy dữ liệu thất bại (Lỗi HTTP: ${res.status}). Đảm bảo link đã bật "Bất kỳ ai có liên kết đều có thể xem".`);
  }
  return await res.text();
}

/* ─── Peacue — Đánh dấu màu (Highlight) ────────────────────────────────────
   Cú pháp lưu trữ y hệt teleprompter.js bản mới (xem HIGHLIGHT_RE ở đó) —
   nhúng thẳng trong chuỗi content dạng: ==text== (màu mặc định amber) hoặc
   ==color:text== (chỉ định màu). KHÔNG đổi cấu trúc PeacueDoc, KHÔNG cần biết
   gì về cú pháp này ở tầng lưu trữ (localStorage) — content vẫn là 1 string
   thuần, chỉ khác là có thể chứa marker "==...==" bên trong. Nhờ vậy 1 văn
   bản đã đánh dấu ở đây mở lên teleprompter.html vẫn hiển thị đúng màu, và
   ngược lại — 2 nơi dùng chung đúng 1 quy ước. */
type PeacueHighlightColor = "amber" | "red" | "green" | "blue" | "purple";

// hex ở đây CHỈ dùng để dựng con trỏ chuột SVG (data URI) bên dưới — data URI
// là chuỗi tĩnh, KHÔNG thể chứa var(--x) để trình duyệt tự resolve màu như
// trong style thường. Đây là bản sao BẮT BUỘC (không phải hard-code tuỳ tiện)
// của đúng giá trị hex đã khai ở --palette-warning/danger/success/info/purple
// trong tokens.css — mọi nơi HIỂN THỊ khác (mark, swatch...) vẫn dùng var(),
// chỉ riêng con trỏ chuột mới cần tới hex thô này.
const PEACUE_HIGHLIGHT_COLORS: { id: PeacueHighlightColor; label: string; varName: string; hex: string }[] = [
  { id: "amber",  label: "Vàng cam",   varName: "--palette-warning", hex: "#f59e0b" },
  { id: "red",    label: "Đỏ",         varName: "--palette-danger",  hex: "#ef4444" },
  { id: "green",  label: "Xanh lá",    varName: "--palette-success", hex: "#10b981" },
  { id: "blue",   label: "Xanh dương", varName: "--palette-info",    hex: "#3b82f6" },
  { id: "purple", label: "Tím",        varName: "--palette-purple",  hex: "#8b5cf6" },
];
const PEACUE_HIGHLIGHT_VAR: Record<PeacueHighlightColor, string> = Object.fromEntries(
  PEACUE_HIGHLIGHT_COLORS.map(c => [c.id, c.varName])
) as Record<PeacueHighlightColor, string>;

/** Con trỏ chuột dạng chấm tròn to màu — thay cho crosshair mặc định, để
 *  người dùng thấy rõ ngay "đầu bút" đang ở đâu và đang giữ màu gì trong lúc
 *  quét. Hotspot đặt đúng tâm chấm (11,11 trên khung 22×22) để điểm bấm/chạm
 *  thực sự khớp tâm hình tròn, không lệch về góc trên-trái như mặc định. */
function peacueBrushCursor(hex: string): string {
  const svg = `<svg xmlns='http://www.w3.org/2000/svg' width='22' height='22'><circle cx='11' cy='11' r='9' fill='${hex}' fill-opacity='0.85' stroke='white' stroke-width='2'/></svg>`;
  return `url("data:image/svg+xml,${encodeURIComponent(svg)}") 11 11, auto`;
}

// Style theo màu, tính SẴN 1 LẦN ở module-level (không tạo object mới lúc
// render — văn bản dài có thể có hàng trăm từ được tô cùng lúc).
// CHỦ Ý KHÔNG có padding: nếu thêm padding cho riêng từ đang được tô, từ đó
// sẽ RỘNG HƠN lúc chưa tô → đẩy xô các từ phía sau trên cùng dòng ngay tại
// thời điểm tô → cảm giác "giãn dòng"/giật hình khi quét qua từng từ mới.
// Bỏ hẳn padding để việc tô màu CHỈ đổi màu nền/chữ, không đổi kích thước
// từ — dòng đứng yên tuyệt đối trong lúc quét.
//
// BO GÓC THEO VỊ TRÍ TRONG CHUỖI (fix "hình răng cưa" ở chỗ nối 2 từ cùng
// màu): mỗi từ/khoảng-trắng-bắc-cầu là 1 <span> RIÊNG, nếu span nào cũng tự
// bo tròn cả 4 góc thì tại mỗi chỗ 2 span cùng màu nằm sát nhau sẽ lộ ra 1
// cặp góc lõm-vào/lồi-ra — dù màu nền khớp tuyệt đối, viền bo tròn độc lập
// của từng span vẫn tạo vết khía như răng cưa. Cách xử lý ĐÚNG (giống pill/
// capsule ghép nhiều mảnh): chỉ bo tròn ở 2 ĐẦU NGOÀI CÙNG của cả chuỗi liền
// màu, còn mọi mối nối ở giữa để vuông (border-radius: 0) — khi đó nền màu
// của các span liền kề ghép khít thành 1 khối chữ nhật duy nhất, chỉ có 2
// đầu chuỗi mới thấy bo tròn. 4 biến thể dưới đây tính sẵn cho từng vị trí
// có thể có (solo/start/middle/end) × 5 màu — PeacueEditorLine chỉ cần CHỌN
// đúng biến thể theo vị trí thực tế của từng token, không tạo object mới
// lúc render.
type PeacueMarkPosition = "solo" | "start" | "middle" | "end";

const PEACUE_HIGHLIGHT_MARK_STYLE: Record<PeacueHighlightColor, Record<PeacueMarkPosition, React.CSSProperties>> =
  Object.fromEntries(
    PEACUE_HIGHLIGHT_COLORS.map(c => {
      const backgroundColor = `color-mix(in srgb, var(${c.varName}) 35%, transparent)`;
      const color = "var(--color-text-primary)";
      const byPos: Record<PeacueMarkPosition, React.CSSProperties> = {
        solo:   { backgroundColor, color, borderRadius: "0.15em" },
        start:  { backgroundColor, color, borderRadius: "0.15em 0 0 0.15em" },
        middle: { backgroundColor, color, borderRadius: "0" },
        end:    { backgroundColor, color, borderRadius: "0 0.15em 0.15em 0" },
      };
      return [c.id, byPos];
    })
  ) as Record<PeacueHighlightColor, Record<PeacueMarkPosition, React.CSSProperties>>;

// Regex + quy ước "amber = không cần tiền tố màu" — PHẢI khớp chính xác với
// HIGHLIGHT_RE/wrapMark() trong teleprompter.js và index.html (bản mới).
const PEACUE_HIGHLIGHT_RE = /==(?:(amber|red|green|blue|purple):)?(.+?)==/gi;

/** Tách 1 dòng text thô thành các đoạn {text, color}. color=null nghĩa là
 *  đoạn không được đánh dấu. "==" lẻ hoặc tên màu không hợp lệ → coi cả dòng
 *  là text thường (không throw, không vỡ hiển thị) — mirror đúng hành vi
 *  setLineContent()/buildEditorHtml() gốc. */
function peacueParseHighlights(line: string): { text: string; color: PeacueHighlightColor | null }[] {
  if (!line.includes("==")) return [{ text: line, color: null }];
  PEACUE_HIGHLIGHT_RE.lastIndex = 0;
  const segments: { text: string; color: PeacueHighlightColor | null }[] = [];
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  let found = false;
  while ((match = PEACUE_HIGHLIGHT_RE.exec(line)) !== null) {
    found = true;
    const color = (match[1] || "amber").toLowerCase() as PeacueHighlightColor;
    if (match.index > lastIndex) segments.push({ text: line.slice(lastIndex, match.index), color: null });
    segments.push({ text: match[2], color });
    lastIndex = PEACUE_HIGHLIGHT_RE.lastIndex;
  }
  if (!found) return [{ text: line, color: null }];
  if (lastIndex < line.length) segments.push({ text: line.slice(lastIndex), color: null });
  return segments;
}

/** Đơn vị nhỏ nhất người dùng có thể "chạm để đánh dấu" trong PeacueHighlightModal.
 *  isWord=false = khoảng trắng nối giữa các từ, không tương tác được (giữ
 *  nguyên để ráp lại chính xác 100% khi lưu). */
interface PeacueWordToken {
  key: string;
  text: string;
  isWord: boolean;
  color: PeacueHighlightColor | null;
}

/** content thô → lưới token theo dòng/từ, dùng để render UI "chạm-để-tô-màu".
 *  Mỗi dòng tách theo {text,color} (peacueParseHighlights) rồi tách tiếp
 *  theo khoảng trắng trong TỪNG đoạn — từ bên trong 1 đoạn đã đánh dấu kế
 *  thừa đúng màu của đoạn đó. */
function peacueTextToTokens(text: string): PeacueWordToken[][] {
  return text.split("\n").map((line, lineIdx) => {
    const segments = peacueParseHighlights(line);
    const tokens: PeacueWordToken[] = [];
    let k = 0;
    segments.forEach(seg => {
      seg.text.split(/(\s+)/).filter(p => p !== "").forEach(part => {
        const isSpace = /^\s+$/.test(part);
        tokens.push({ key: `${lineIdx}-${k++}`, text: part, isWord: !isSpace, color: isSpace ? null : seg.color });
      });
    });
    return tokens;
  });
}

/** Chiều ngược lại peacueTextToTokens — ráp token về đúng chuỗi content thô
 *  (kèm "==color:...=="). Các từ LIÊN TIẾP cùng màu (kể cả khoảng trắng nối
 *  giữa chúng) được gộp vào chung 1 marker duy nhất thay vì mỗi từ 1 cặp "=="
 *  riêng — tránh sinh nhiều marker rời rạc sát nhau không cần thiết khi
 *  người dùng kéo tay đánh dấu liền một mạch nhiều từ. */
function peacueTokensToText(lines: PeacueWordToken[][]): string {
  return lines.map(tokens => {
    let out = "";
    let i = 0;
    while (i < tokens.length) {
      const t = tokens[i];
      if (!t.isWord || t.color === null) { out += t.text; i++; continue; }

      let j = i;
      let chunk = "";
      while (j < tokens.length) {
        const cur = tokens[j];
        if (cur.isWord) {
          if (cur.color !== t.color) break;
          chunk += cur.text;
          j++;
        } else {
          const next = tokens[j + 1];
          if (next && next.isWord && next.color === t.color) { chunk += cur.text; j++; }
          else break;
        }
      }
      out += t.color === "amber" ? `==${chunk}==` : `==${t.color}:${chunk}==`;
      i = j;
    }
    return out;
  }).join("\n");
}

/* ─── Shared Sub-components ─────────────────────────────────── */
function PathInput({
  label, placeholder = "Chọn file hoặc thả vào đây...", accept,
  value, onChange, onClear, hint, multiple, directory, badge
}: {
  label?: string; placeholder?: string; accept?: string;
  value: string; onChange: (v: string, files?: FileList) => void;
  onClear?: () => void; hint?: string; multiple?: boolean; directory?: boolean;
  badge?: React.ReactNode; // Thêm prop hỗ trợ hiển thị huy hiệu trạng thái (OK)
}) {
  const inputRef = useRef<HTMLInputElement>(null);
  const [drag, setDrag] = useState(false);

  const handleDrop = useCallback((e: React.DragEvent) => {
    e.preventDefault(); setDrag(false);
    const f = e.dataTransfer.files[0];
    // Đã fix: Trả về cả danh sách files để các tab xử lý file nhị phân hoạt động đúng
    if (f) onChange(f.name, e.dataTransfer.files);
  }, [onChange]);

  return (
    <div className="form-group">
      {label && <label className="label">{label}</label>}
      <div
        className={`dropzone ${drag ? "is-dragging" : ""}`}
        onDragOver={e => { e.preventDefault(); setDrag(true); }}
        onDragLeave={() => setDrag(false)}
        onDrop={handleDrop}
      >
        <UploadCloud size={14} className="dropzone__icon" />
        <input
          className="dropzone__text"
          value={value}
          placeholder={placeholder}
          onChange={e => onChange(e.target.value)}
          readOnly
        />
        
        {/* Nơi hiển thị huy hiệu trạng thái (badge) */}
        {badge}

        {value && onClear && (
          <button className="dropzone__clear" onClick={onClear} title="Xóa">
            <X size={13} />
          </button>
        )}
        <button className="btn btn--outline btn--sm" onClick={() => inputRef.current?.click()}>
          <FolderOpen size={14} /> Chọn
        </button>
        <input
          ref={inputRef} type="file" accept={accept}
          className="d-none"
          multiple={multiple}
          {...(directory ? { webkitdirectory: "", directory: "" } as React.InputHTMLAttributes<HTMLInputElement> : {})}
          onChange={e => {
            const files = e.target.files;
            if (files && files.length > 0) {
              const name = directory
                ? (files[0].webkitRelativePath?.split("/")[0] || files[0].name)
                : (files.length > 1 ? `${files.length} files` : files[0].name);
              onChange(name, files);
            }
          }}
        />
      </div>
      {hint && <p className="form-hint">{hint}</p>}
    </div>
  );
}

type LogEntry = { time: string; message: string; type: "normal" | "info" | "success" | "error" | "warning" };

function TerminalBox({ entries, placeholder = "Log sẽ hiển thị tại đây..." }: {
  entries: LogEntry[]; placeholder?: string;
}) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (ref.current) ref.current.scrollTop = ref.current.scrollHeight;
  }, [entries]);

  return (
    <div className="console-box" ref={ref}>
      {entries.length === 0
        ? <span className="console-box__line console-box__line--muted">{placeholder}</span>
        : entries.map((e, i) => (
          <div key={i} className={`console-box__line${e.type !== "normal" ? ` console-box__line--${e.type}` : ""}`}>
            <span className="console-box__time">[{e.time}]</span>{e.message}
          </div>
        ))
      }
    </div>
  );
}

function useTerminal() {
  const [entries, setEntries] = useState<LogEntry[]>([]);
  const log = useCallback((message: string, type: LogEntry["type"] = "normal") => {
    const time = new Date().toLocaleTimeString("vi-VN");
    setEntries(p => [...p, { time, message, type }]);
  }, []);
  const clear = useCallback(() => setEntries([]), []);
  return { entries, log, clear };
}

function LogBox({ content, placeholder = "Kết quả sẽ hiển thị tại đây..." }: {
  content: string; placeholder?: string;
}) {
  return (
    <div className="console-box">
      {content
        ? <pre className="console-box__line m-0">{content}</pre>
        : <span className="console-box__line console-box__line--muted">{placeholder}</span>
      }
    </div>
  );
}

function SectionCard({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="card">
      <div className="card__header">
        <h3 className="card__title">{title}</h3>
      </div>
      {children}
    </div>
  );
}

function ComingSoon({ feature }: { feature: string }) {
  return (
    <div className="d-flex flex-col items-center text-center gap-2 p-8 text-secondary">
      <Cpu size={20} />
      <p className="m-0 text-main">Logic cho <strong className="text-primary">{feature}</strong> đang được phát triển.</p>
      <span className="text-sm text-muted">Giao diện đã sẵn sàng — chức năng sẽ được tích hợp trong phiên bản tiếp theo.</span>
    </div>
  );
}

/* ─── Tab: Peacue (Máy nhắc chữ / Teleprompter) ──────────────────────────
   Tham khảo index.html (bản PHP gốc) cho 3 cách nạp văn bản: Google Doc Link /
   Tải file .txt / Dán nội dung trực tiếp. Khác với bản gốc, toàn bộ dữ liệu
   được lưu trong localStorage của trình duyệt — không gọi api.php, không cần
   lưu trữ lâu dài trên server. Khi bấm "Xem", teleprompter.html tĩnh (bản gốc)
   được mở ở tab mới với ?source=local&id=..., tự đọc lại localStorage.

   RÀ SOÁT 4-TẦNG (đối chiếu tools.css thật — xem MAP class ở đầu file đó):
   - 3 cách nạp văn bản dùng .segmented/.segmented__btn (forms.css) — đây là
     lựa chọn "1 trong N phương án tương đương" (giống Subdomain/Custom domain),
     KHÔNG dùng .subtab-bar/.subtab-btn (dành riêng cho việc chuyển giữa các
     CÔNG CỤ CON có màu thương hiệu riêng qua biến --accent, vd FCP7↔CapCut).
   - Danh sách văn bản dùng .card-list/.card-row (cards.css) thay vì tự ghép
     utility rời — đúng tinh thần "danh sách gọn bên trong 1 khung card" mà
     cards.css đã mô tả, và khớp với việc panel tab ngoài cùng
     (ToolsPage.tsx, role="tabpanel") đã tự bọc sẵn .card rồi nên KHÔNG bọc
     thêm SectionCard (.card lồng .card) ở đây nữa.
   - Cả hàng .card-row có sẵn cursor:pointer nên bấm bất kỳ đâu trên hàng =
     Xem; chỉ nút Xoá (hành động phá huỷ) mới cần tách riêng thành
     .btn-icon.btn--danger, kèm stopPropagation để không kích hoạt Xem.
   - Badge nguồn dữ liệu dùng đúng .status-pill--info (Google Doc) /
     --purple (File tải lên) / --success (Soạn thảo) — 2 biến thể info/purple
     được bổ sung riêng cho tab này ở tools.css, không còn dùng .status-pill
     trần (không màu) như bản nháp đầu tiên.
   - Ô "Dán nội dung" dùng thẳng .textarea (forms.css đã có padding/min-height
     theo token sẵn) thay vì .input--sm + style inline ghi đè padding/height —
     bản trước hard-code "0.75rem 1rem"/"9rem" là vi phạm đúng quy tắc
     "tuyệt đối không hard-code spacing thô" của 4_tier_structure.txt.
   - Link "Mở Google Doc gốc" KHÔNG gắn .text-primary (token đó là màu chữ
     tiêu đề gần đen, sẽ đè mất màu link olive mặc định của thẻ <a> —
     xem typography.css mục 3) — bỏ hẳn class màu, để <a> tự ăn màu gốc. */
const PEACUE_INPUT_TABS: { id: PeacueSource; label: string }[] = [
  { id: "link",  label: "Google Doc Link" },
  { id: "file",  label: "Tải file văn bản" },
  { id: "paste", label: "Dán nội dung" },
];

/* ─── PeacueEditorLine ────────────────────────────────────────────────────
   Tách riêng 1 dòng thành component memo() để khi markWordAt() đổi màu 1 từ,
   CHỈ dòng chứa từ đó re-render — các dòng còn lại giữ nguyên tokens array
   REFERENCE cũ (xem applyHitsToLines: chỉ .slice() đúng dòng bị đụng tới)
   nên memo() tự bail-out, không tính lại JSX cho hàng trăm/nghìn <span> ở
   những dòng không liên quan. Đây là phần cốt lõi giúp thao tác kéo tô mượt
   trên văn bản dài — nếu không tách, mỗi lần đổi màu 1 từ sẽ buộc React
   duyệt lại toàn bộ tài liệu dù chỉ 1 từ đổi.

   RENDER THEO 2 BƯỚC — để vừa liền mạch (không hở khoảng trắng) vừa không
   còn "răng cưa" (không lộ góc bo ở giữa chuỗi):

   Bước 1 — effColors: màu HIỂN THỊ của từng token, coi khoảng trắng nằm
   giữa 2 từ CÙNG màu là "thuộc luôn về màu đó" (bắc cầu) — nếu không, mỗi
   từ tô xong sẽ có 1 khoảng trắng trắng hở ở giữa, nhìn như 2 mảng tách rời
   dù cùng màu. peacueTokensToText() lúc lưu đã tự gộp đúng các từ liền màu
   (kèm khoảng trắng nối) vào 1 marker "==...==" duy nhất từ trước — bước
   này chỉ khớp lại đúng cách hiển thị cho giống, không đổi gì ở lưu trữ.

   Bước 2 — vị trí trong chuỗi: mỗi token màu (kể cả khoảng trắng bắc cầu) là
   1 <span> RIÊNG; nếu span nào cũng tự bo tròn cả 4 góc thì tại MỌI chỗ nối
   giữa 2 span cùng màu sẽ lộ ra 1 cặp góc lõm/lồi — dù nền màu khớp tuyệt
   đối, viền bo độc lập của từng span vẫn tạo vết khía như răng cưa (đây
   chính xác là điều đã thấy: "mark có bo tròn nên nối vào nhau không khít").
   Xử lý ĐÚNG (như ghép nhiều mảnh thành 1 viên pill/capsule): so effColors
   của token liền trước/liền sau để biết token hiện tại là điểm BẮT ĐẦU,
   Ở GIỮA, KẾT THÚC, hay ĐƠN LẺ của cả chuỗi liền màu — rồi chọn đúng biến
   thể border-radius tương ứng (PEACUE_HIGHLIGHT_MARK_STYLE, đã tính sẵn ở
   module-level, không tạo object mới lúc render). Chỉ 2 đầu ngoài cùng của
   chuỗi mới bo tròn, mọi mối nối bên trong để vuông — nền màu của các span
   liền kề nhờ vậy ghép khít thành 1 khối chữ nhật duy nhất. */
const PeacueEditorLine = memo(function PeacueEditorLine({
  tokens,
  lineIdx,
}: {
  tokens: PeacueWordToken[];
  lineIdx: number;
}) {
  const effColors: (PeacueHighlightColor | null)[] = tokens.map((tok, i) => {
    if (tok.isWord) return tok.color;
    const prevTok = tokens[i - 1];
    const nextTok = tokens[i + 1];
    return prevTok?.isWord && nextTok?.isWord && prevTok.color && prevTok.color === nextTok.color
      ? prevTok.color
      : null;
  });

  return (
    <div>
      {tokens.length === 0 ? "\u00A0" : tokens.map((tok, tokenIdx) => {
        const color = effColors[tokenIdx];
        let style: React.CSSProperties | undefined;
        if (color) {
          const isStart = effColors[tokenIdx - 1] !== color;
          const isEnd = effColors[tokenIdx + 1] !== color;
          const position: PeacueMarkPosition = isStart && isEnd ? "solo" : isStart ? "start" : isEnd ? "end" : "middle";
          style = PEACUE_HIGHLIGHT_MARK_STYLE[color][position];
        }
        return tok.isWord ? (
          <span key={tok.key} data-peacue-word="1" data-line={lineIdx} data-token={tokenIdx} style={style}>
            {tok.text}
          </span>
        ) : (
          <span key={tok.key} style={style}>{tok.text}</span>
        );
      })}
    </div>
  );
});

/* ─── PeacueHighlightModal ────────────────────────────────────────────────
   Thao tác: bấm 1 lần vào 1 màu → màu đó vào trạng thái "giữ" (armed); từ đó
   chạm (chuột/tay) vào từ nào thì TOÀN BỘ từ đó chuyển sang màu đang giữ —
   kể cả khi chỉ chạm/quét qua một phần của từ, luôn snap trọn từ (không theo
   ký tự). Bấm lại đúng màu đang giữ → tắt giữ, quay về đọc/cuộn bình thường.
   Kéo tay (mousedown→mousemove hoặc touchstart→touchmove) trong lúc đang giữ
   màu sẽ "tô" liên tục mọi từ mà con trỏ/ngón tay lướt qua — không cần bấm
   từng từ một. Nút "Bỏ đánh dấu" hoạt động theo đúng cơ chế giữ/tắt y hệt,
   chỉ khác là tô về màu null (xoá dấu) thay vì 1 màu cụ thể.

   Vùng hiển thị NGAY LÀ trình soạn thảo — không có ô nguồn thô + ô xem trước
   tách rời như bản nháp trước, vì mô hình "chạm để tô" đã tự thân vừa sửa
   vừa xem cùng lúc (khác hẳn contenteditable gõ-chữ-tự-do của index.html gốc,
   nơi ĐỒNG THỜI cần gõ chữ lẫn tô màu nên bắt buộc phải là 1 khung soạn thảo
   thật). Modal này CHỈ đánh dấu màu, không đổi nội dung chữ — đúng phạm vi
   được yêu cầu; muốn sửa lại chữ, tạo lại văn bản từ tab nạp liệu.

   MƯỢT KHI KÉO DÀI: mousemove/touchmove có thể bắn hàng chục lần/giây khi
   kéo nhanh; gọi setLines() ngay trên MỖI sự kiện sẽ dồn re-render dày đặc.
   Thay vào đó, các từ chạm qua trong lúc kéo được gom vào 1 hàng đợi
   (pendingHitsRef) và chỉ "xả" (flush) 1 LẦN MỖI KHUNG HÌNH qua
   requestAnimationFrame — không bỏ sót từ nào (khác với chỉ giữ điểm chạm
   mới nhất), chỉ gộp NHIỀU sự kiện trong cùng 1 khung hình thành đúng 1 lần
   cập nhật state. Chạm/bấm đơn lẻ (mousedown/touchstart) vẫn áp dụng NGAY,
   không qua hàng đợi, để cảm giác bấm luôn nhạy tức thì. */
function PeacueHighlightModal({
  doc,
  onClose,
  onSaved,
}: {
  doc: PeacueDoc;
  onClose: () => void;
  onSaved: (updated: PeacueDoc) => void;
}) {
  const [lines, setLines] = useState<PeacueWordToken[][]>(() => peacueTextToTokens(doc.content));
  const [armed, setArmed] = useState<{ mode: "mark"; color: PeacueHighlightColor } | { mode: "unmark" } | null>(null);
  const [saving, setSaving] = useState(false);

  const paintingRef = useRef(false);
  const armedRef = useRef(armed);
  armedRef.current = armed;

  // Vị trí con trỏ/ngón tay ở lần mousemove/touchmove TRƯỚC — dùng để nội
  // suy (xem sampleAlongPath) toàn bộ quãng đường đã đi qua giữa 2 sự kiện,
  // thay vì chỉ xét đúng 1 điểm hiện tại (nguyên nhân chính gây "mất chữ ở
  // giữa" khi quét nhanh — xem giải thích đầy đủ ở sampleAlongPath).
  const lastMousePosRef = useRef<{ x: number; y: number } | null>(null);
  const lastTouchPosRef = useRef<{ x: number; y: number } | null>(null);

  const serialized = useMemo(() => peacueTokensToText(lines), [lines]);
  const hasChanges = serialized !== doc.content;

  // Dừng "tô" bất kể con trỏ/ngón tay rời khỏi vùng nào — gắn ở window thay
  // vì chỉ ở khung soạn thảo để không bị kẹt trạng thái đang tô nếu người
  // dùng nhả chuột/tay ra ngoài khung (kéo nhanh, tay to trên di động…).
  // Đồng thời xoá vị trí đã nhớ để lần kéo TIẾP THEO không nội suy nhầm từ
  // điểm cuối của lượt kéo trước.
  useEffect(() => {
    const stop = () => {
      paintingRef.current = false;
      lastMousePosRef.current = null;
      lastTouchPosRef.current = null;
    };
    window.addEventListener("mouseup", stop);
    window.addEventListener("touchend", stop);
    window.addEventListener("touchcancel", stop);
    return () => {
      window.removeEventListener("mouseup", stop);
      window.removeEventListener("touchend", stop);
      window.removeEventListener("touchcancel", stop);
    };
  }, []);

  const requestClose = useCallback(() => {
    if (hasChanges && !window.confirm("Bạn có thay đổi chưa lưu. Đóng mà không lưu?")) return;
    onClose();
  }, [hasChanges, onClose]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") requestClose(); };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [requestClose]);

  const toggleArmColor = (color: PeacueHighlightColor) => {
    setArmed(prev => (prev && prev.mode === "mark" && prev.color === color) ? null : { mode: "mark", color });
  };
  const toggleArmUnmark = () => {
    setArmed(prev => (prev && prev.mode === "unmark") ? null : { mode: "unmark" });
  };

  const markWordAt = useCallback((lineIdx: number, tokenIdx: number) => {
    const a = armedRef.current;
    if (!a) return;
    setLines(prev => {
      const tok = prev[lineIdx]?.[tokenIdx];
      if (!tok || !tok.isWord) return prev;
      const newColor = a.mode === "mark" ? a.color : null;
      if (tok.color === newColor) return prev; // không đổi gì — khỏi tạo state mới, khỏi re-render thừa
      const nextLine = prev[lineIdx].slice();
      nextLine[tokenIdx] = { ...tok, color: newColor };
      const next = prev.slice();
      next[lineIdx] = nextLine;
      return next;
    });
  }, []);

  // ── Hàng đợi gộp theo khung hình cho thao tác KÉO (xem giải thích ở đầu
  // component). pendingHitsRef gom mọi "lineIdx-tokenIdx" đã chạm qua trong
  // lúc chưa kịp flush; rafIdRef đảm bảo chỉ có đúng 1 rAF đang chờ tại một
  // thời điểm (nhiều lần gọi scheduleHit liên tiếp trong cùng 1 khung hình
  // chỉ cần lên lịch 1 lần).
  const pendingHitsRef = useRef<Set<string>>(new Set());
  const rafIdRef = useRef<number | null>(null);

  const flushPendingHits = useCallback(() => {
    rafIdRef.current = null;
    const hits = pendingHitsRef.current;
    if (hits.size === 0) return;
    pendingHitsRef.current = new Set();
    const a = armedRef.current;
    if (!a) return;
    const newColor = a.mode === "mark" ? a.color : null;

    setLines(prev => {
      // Gom hit theo dòng trước để mỗi dòng bị đụng chỉ .slice() ĐÚNG 1 LẦN
      // dù dòng đó có nhiều từ được chạm qua trong cùng 1 khung hình.
      const byLine = new Map<number, number[]>();
      hits.forEach(key => {
        const sep = key.indexOf("-");
        const l = Number(key.slice(0, sep));
        const t = Number(key.slice(sep + 1));
        if (!byLine.has(l)) byLine.set(l, []);
        byLine.get(l)!.push(t);
      });

      let changed = false;
      const next = prev.slice();
      byLine.forEach((tokenIdxs, lineIdx) => {
        const line = prev[lineIdx];
        if (!line) return;
        let nextLine = line;
        tokenIdxs.forEach(tokenIdx => {
          const tok = nextLine[tokenIdx];
          if (!tok || !tok.isWord || tok.color === newColor) return;
          if (nextLine === line) nextLine = line.slice(); // copy-on-write — chỉ copy khi thật sự có đổi
          nextLine[tokenIdx] = { ...tok, color: newColor };
        });
        if (nextLine !== line) { next[lineIdx] = nextLine; changed = true; }
      });
      return changed ? next : prev;
    });
  }, []);

  const scheduleHit = useCallback((lineIdx: number, tokenIdx: number) => {
    pendingHitsRef.current.add(`${lineIdx}-${tokenIdx}`);
    if (rafIdRef.current !== null) return; // đã có 1 rAF đang chờ xả — khỏi lên lịch thêm
    rafIdRef.current = requestAnimationFrame(flushPendingHits);
  }, [flushPendingHits]);

  // Huỷ rAF còn treo nếu modal đóng giữa lúc đang kéo tay — tránh setState
  // sau khi component đã unmount.
  useEffect(() => {
    return () => { if (rafIdRef.current !== null) cancelAnimationFrame(rafIdRef.current); };
  }, []);

  // Đọc data-line/data-token từ phần tử .peacue-word gần nhất — dùng chung
  // cho cả chuột lẫn chạm (chạm cần thêm elementFromPoint, xem bên dưới).
  const hitFromElement = (el: Element | null): { line: number; token: number } | null => {
    const wordEl = el?.closest('[data-peacue-word="1"]') as HTMLElement | null;
    if (!wordEl) return null;
    const line = Number(wordEl.dataset.line);
    const token = Number(wordEl.dataset.token);
    if (Number.isNaN(line) || Number.isNaN(token)) return null;
    return { line, token };
  };

  // NGUYÊN NHÂN THẬT SỰ của việc "mất chữ ở giữa khi quét nhanh": mousemove/
  // touchmove chỉ báo TOẠ ĐỘ HIỆN TẠI tại thời điểm sự kiện bắn ra — trình
  // duyệt KHÔNG bắn sự kiện cho từng pixel di chuyển, mà giới hạn tần suất
  // (thường ăn theo tần số quét màn hình). Quét tay càng nhanh, khoảng cách
  // giữa 2 điểm được báo càng xa nhau — bất kỳ từ nào nằm GIỮA 2 điểm đó mà
  // không trùng đúng điểm nào thì never được kiểm tra, nên bị bỏ sót. Việc
  // gộp cập nhật theo khung hình ở scheduleHit (đã làm ở bản trước) chỉ gộp
  // phần RENDER, không giải quyết được việc này — phải nội suy NHIỀU điểm
  // dọc theo đường thẳng nối vị trí trước và vị trí hiện tại, rồi kiểm tra
  // elementFromPoint tại từng điểm, để không điểm nào giữa đường bị bỏ qua.
  // STEP=4px đủ nhỏ so với bề rộng 1 ký tự/khoảng trắng ở font-size hiện tại
  // (~14px, ký tự rộng ~7-8px) để không lọt qua cả từ 1 ký tự. MAX_SAMPLES
  // chặn trần số điểm nội suy trong 1 sự kiện — phòng trường hợp khoảng
  // cách bất thường lớn (chuột "dạt" khi rời/vào lại cửa sổ) không làm treo
  // trình duyệt; ở tốc độ kéo thực tế của người dùng, ngưỡng này gần như
  // không bao giờ chạm tới.
  const sampleAlongPath = (from: { x: number; y: number } | null, to: { x: number; y: number }) => {
    if (!from) {
      const hit = hitFromElement(document.elementFromPoint(to.x, to.y));
      if (hit) scheduleHit(hit.line, hit.token);
      return;
    }
    const dx = to.x - from.x;
    const dy = to.y - from.y;
    const dist = Math.hypot(dx, dy);
    const STEP = 4;
    const MAX_SAMPLES = 80;
    const steps = Math.min(MAX_SAMPLES, Math.max(1, Math.ceil(dist / STEP)));
    for (let i = 1; i <= steps; i++) {
      const t = i / steps;
      const hit = hitFromElement(document.elementFromPoint(from.x + dx * t, from.y + dy * t));
      if (hit) scheduleHit(hit.line, hit.token);
    }
  };

  const handleMouseDown = (e: React.MouseEvent) => {
    if (!armedRef.current) return;
    const hit = hitFromElement(e.target as Element);
    if (!hit) return;
    paintingRef.current = true;
    lastMousePosRef.current = { x: e.clientX, y: e.clientY };
    markWordAt(hit.line, hit.token); // áp dụng ngay — bấm đơn lẻ phải nhạy tức thì
  };
  const handleMouseMove = (e: React.MouseEvent) => {
    if (!paintingRef.current || !armedRef.current) return;
    const cur = { x: e.clientX, y: e.clientY };
    sampleAlongPath(lastMousePosRef.current, cur);
    lastMousePosRef.current = cur;
  };
  const handleTouchStart = (e: React.TouchEvent) => {
    if (!armedRef.current) return;
    const hit = hitFromElement(e.target as Element);
    if (!hit) return;
    paintingRef.current = true;
    const t = e.touches[0];
    lastTouchPosRef.current = t ? { x: t.clientX, y: t.clientY } : null;
    markWordAt(hit.line, hit.token);
  };
  const handleTouchMove = (e: React.TouchEvent) => {
    if (!paintingRef.current || !armedRef.current) return;
    const touch = e.touches[0];
    if (!touch) return;
    const cur = { x: touch.clientX, y: touch.clientY };
    sampleAlongPath(lastTouchPosRef.current, cur);
    lastTouchPosRef.current = cur;
    e.preventDefault(); // chặn cuộn trang trong lúc đang kéo tay tô nhiều từ
  };

  const handleSave = () => {
    if (serialized.trim() === "") return;
    setSaving(true);
    const updated: PeacueDoc = {
      ...doc,
      content: serialized,
      title: peacueExtractTitle(serialized),
      size: peacueContentSizeKB(serialized),
    };
    const all = peacueLoadDocs();
    // Đưa lên đầu danh sách — mirror hành vi list sort-by-mtime-desc của
    // api.php gốc (sửa xong thì tự nổi lên đầu, giống 1 file vừa modify).
    const next = [updated, ...all.filter(d => d.id !== doc.id)];
    const ok = peacueSaveDocs(next);
    setSaving(false);
    if (ok) onSaved(updated);
  };

  // Con trỏ dạng chấm tròn to, đổi màu theo đúng màu đang giữ — thay cho
  // crosshair mặc định để thấy rõ "đầu bút" đang ở đâu trong lúc quét.
  // Chế độ Bỏ đánh dấu dùng chấm xám trung tính (không gắn với màu nào).
  const cursorValue = !armed
    ? "default"
    : armed.mode === "mark"
      ? peacueBrushCursor(PEACUE_HIGHLIGHT_COLORS.find(c => c.id === armed.color)!.hex)
      : peacueBrushCursor("#94a3b8");

  return (
    <div className="modal-overlay" onClick={requestClose}>
      <div className="modal modal--lg" onClick={e => e.stopPropagation()}>
        <div className="modal__header">
          <div>
            <h3 className="modal__title">Đánh dấu văn bản</h3>
            <p className="modal__subtitle">{doc.title}</p>
          </div>
          <button type="button" className="btn-close" onClick={requestClose} title="Đóng">
            <X size={16} />
          </button>
        </div>

        <div className="modal__body">
          <p className="form-hint" style={{ marginBottom: "var(--spacing-3)" }}>
            {armed
              ? "Đang giữ màu — chạm hoặc kéo qua các từ để đánh dấu, bấm lại vào màu đó để tắt và cuộn bình thường."
              : "Chọn 1 màu để bắt đầu đánh dấu, hoặc cuộn/đọc bình thường nếu chưa chọn màu nào."}
          </p>

          <div className="d-flex flex-wrap items-center gap-3" style={{ marginBottom: "var(--spacing-4)" }}>
            <div className="color-swatch-row">
              {PEACUE_HIGHLIGHT_COLORS.map(c => {
                const isArmed = armed?.mode === "mark" && armed.color === c.id;
                return (
                  <button
                    key={c.id}
                    type="button"
                    className="color-swatch"
                    style={{
                      backgroundColor: `var(${c.varName})`,
                      boxShadow: isArmed ? `0 0 0 3px color-mix(in srgb, var(${c.varName}) 45%, transparent)` : undefined,
                      transform: isArmed ? "scale(1.15)" : undefined,
                    }}
                    title={`${c.label}${isArmed ? " — đang giữ" : ""}`}
                    onClick={() => toggleArmColor(c.id)}
                  />
                );
              })}
            </div>
            <button
              type="button"
              className={armed?.mode === "unmark" ? "btn btn--danger btn--sm" : "btn btn--outline btn--sm"}
              onClick={toggleArmUnmark}
            >
              <Eraser size={13} /> Bỏ đánh dấu
            </button>
          </div>

          <div
            className="textarea"
            style={{
              minHeight: "16rem",
              maxHeight: "50vh",
              overflowY: "auto",
              whiteSpace: "pre-wrap",
              wordBreak: "break-word",
              lineHeight: "var(--leading-relaxed)",
              cursor: cursorValue,
              userSelect: armed ? "none" : "text",
              touchAction: armed ? "none" : "auto",
            }}
            onMouseDown={handleMouseDown}
            onMouseMove={handleMouseMove}
            onTouchStart={handleTouchStart}
            onTouchMove={handleTouchMove}
          >
            {lines.map((tokens, lineIdx) => (
              <PeacueEditorLine key={lineIdx} tokens={tokens} lineIdx={lineIdx} />
            ))}
          </div>
        </div>

        <div className="modal__footer">
          <button type="button" className="btn btn--cancel" onClick={requestClose}>Hủy</button>
          <button type="button" className="btn btn--primary" onClick={handleSave} disabled={!hasChanges || saving}>
            {saving && <span className="btn-spinner" />}
            {saving ? "Đang lưu..." : "Lưu thay đổi"}
          </button>
        </div>
      </div>
    </div>
  );
}

function TabPeacue() {
  const [inputMode, setInputMode] = useState<PeacueSource>("link");
  const [docUrl, setDocUrl] = useState("");
  const [pasteContent, setPasteContent] = useState("");
  const [txtFileName, setTxtFileName] = useState("");
  const [txtFile, setTxtFile] = useState<File | null>(null);

  const [status, setStatus] = useState<"idle" | "loading" | "done" | "error">("idle");
  const [msg, setMsg] = useState("");
  const busy = status === "loading";

  const [docs, setDocs] = useState<PeacueDoc[]>([]);
  const [editingDoc, setEditingDoc] = useState<PeacueDoc | null>(null);

  useEffect(() => { setDocs(peacueLoadDocs()); }, []);

  const resetInputs = () => {
    setDocUrl(""); setPasteContent(""); setTxtFileName(""); setTxtFile(null);
  };

  const handleSubmit = async () => {
    let content = "";
    let url = "";

    if (inputMode === "link") {
      const trimmed = docUrl.trim();
      if (!trimmed) { setStatus("error"); setMsg("Vui lòng dán link Google Doc!"); return; }
      setStatus("loading"); setMsg("");
      try {
        content = await peacueFetchGoogleDoc(trimmed);
        url = trimmed;
      } catch (err) {
        setStatus("error");
        setMsg(err instanceof Error ? err.message : "Lỗi không xác định khi lấy dữ liệu Google Doc.");
        return;
      }
    } else if (inputMode === "file") {
      if (!txtFile) { setStatus("error"); setMsg("Vui lòng chọn một file văn bản để xử lý!"); return; }
      setStatus("loading"); setMsg("");
      try {
        content = await txtFile.text();
      } catch {
        setStatus("error"); setMsg("Lỗi trong quá trình đọc file.");
        return;
      }
    } else {
      const trimmed = pasteContent.trim();
      if (!trimmed) { setStatus("error"); setMsg("Vui lòng điền nội dung văn bản vào khung!"); return; }
      setStatus("loading"); setMsg("");
      content = pasteContent;
    }

    if (content.trim() === "") {
      setStatus("error"); setMsg("Nội dung trống, không thể xử lý.");
      return;
    }

    const doc: PeacueDoc = {
      id: `doc_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`,
      title: peacueExtractTitle(content),
      source: inputMode,
      url,
      content,
      createdAt: Date.now(),
      size: peacueContentSizeKB(content),
    };

    const next = [doc, ...docs];
    const ok = peacueSaveDocs(next);

    if (!ok) {
      setStatus("error");
      setMsg("Không thể lưu vào bộ nhớ trình duyệt (localStorage đầy hoặc bị chặn) — thử xoá bớt văn bản cũ.");
      return;
    }

    setDocs(next);
    setStatus("done");
    setMsg("Lưu trữ và cấu trúc dữ liệu thành công!");
    resetInputs();
  };

  const handleView = (doc: PeacueDoc) => {
    const url = `${PEACUE_BASE}/teleprompter.html?source=local&id=${encodeURIComponent(doc.id)}`;
    window.open(url, "_blank", "noopener");
  };

  const handleDelete = (id: string) => {
    if (!window.confirm("Bạn có chắc chắn muốn xóa văn bản này? Không thể khôi phục.")) return;
    const next = docs.filter(d => d.id !== id);
    if (peacueSaveDocs(next)) setDocs(next);
  };

  const sourceBadge = (source: PeacueSource) => {
    if (source === "link") return <span className="status-pill status-pill--info"><Link2 size={11} /> Google Doc</span>;
    if (source === "file") return <span className="status-pill status-pill--purple"><UploadCloud size={11} /> File tải lên</span>;
    return <span className="status-pill status-pill--success"><FileText size={11} /> Soạn thảo</span>;
  };

  // Dòng kết quả: error dùng thẳng .form-error (forms.css) — cùng công thức
  // font-size-sm/font-weight-500/màu danger, tránh ghép lại 3 utility cho
  // đúng 1 việc đã có sẵn 1 class lo trọn. 3 trạng thái còn lại (done/loading/
  // idle) không có component class tương ứng nên vẫn ghép utility — cùng quy
  // ước 4 trạng thái (idle/loading/done/error) mà TabLrC1 (định nghĩa xa hơn
  // trong file này) cũng đang dùng cho dòng kết quả của nó.
  const statusMsgClassName =
    status === "error" ? "form-error" :
    status === "done"  ? "text-sm font-medium text-success" :
    status === "loading" ? "text-sm font-medium text-info" :
    "text-sm font-medium text-secondary";

  return (
    <div className="d-flex flex-col gap-5">
      <div className="tool-hero" style={{ "--tool-color": "#f59e0b" } as React.CSSProperties}>
        <div className="tool-hero__badge">
          <ScrollText size={16} />
        </div>
        <div>
          <h3 className="card__title">Peacue — Máy nhắc chữ (Teleprompter)</h3>
          <p className="card__subtitle">
            Nạp văn bản từ Google Doc, file .txt hoặc dán trực tiếp — dữ liệu lưu ngay trên trình duyệt này (localStorage).
          </p>
        </div>
      </div>

      {/* Chọn cách nạp văn bản — 1 trong 3 phương án tương đương */}
      <div className="segmented">
        {PEACUE_INPUT_TABS.map(t => (
          <button
            key={t.id}
            type="button"
            className={`segmented__btn ${inputMode === t.id ? "is-active" : ""}`}
            onClick={() => { setInputMode(t.id); setStatus("idle"); setMsg(""); }}
          >
            {t.label}
          </button>
        ))}
      </div>

      {/* PEACUE_MODE_PANEL_MIN_HEIGHT: 3 chế độ (link/file/paste) có nội dung
          cao thấp khác nhau — input 1 dòng vs textarea nhiều dòng — nếu để tự
          nhiên, bấm đổi chế độ sẽ làm cả khung form giãn/co theo, gây giật
          layout. Bọc chung 1 khung có min-height cố định + justify-center để
          nội dung thấp hơn (vd Link/File) được canh giữa thay vì dồn lên đỉnh
          rồi để trống phía dưới. Giá trị 7rem ước lượng từ 1 dòng label +
          1 ô nhập + 1-2 dòng form-hint (chiều cao phổ biến nhất trong 3 chế
          độ), không có token spacing nào khớp sẵn nên đây là ngoại lệ cục bộ
          — cùng tinh thần với --tool-color (giá trị chỉ áp cho riêng khối
          này, không đưa vào utilities.css/forms.css dùng chung). */}
      <div className="d-flex flex-col gap-4">
        <div className="d-flex flex-col justify-center" style={{ minHeight: "7rem" }}>
          {inputMode === "link" && (
            <div className="form-group">
              <label className="label">Link Google Doc</label>
              <input
                type="url"
                className="input input--sm"
                placeholder="Dán link Google Doc tại đây..."
                value={docUrl}
                onChange={e => setDocUrl(e.target.value)}
              />
              <p className="form-hint">
                ⚠️ File Google Doc phải bật chế độ "Bất kỳ ai có liên kết đều có thể xem". Do giới hạn CORS của trình
                duyệt, một số Google Doc có thể không tải trực tiếp được — nếu gặp lỗi, hãy dùng "Dán nội dung" thay thế.
              </p>
            </div>
          )}

          {inputMode === "file" && (
            <PathInput
              label="File văn bản (.txt)"
              placeholder="Chọn file .txt (UTF-8)..."
              accept=".txt"
              value={txtFileName}
              onChange={(name, files) => { setTxtFileName(name); setTxtFile(files?.[0] ?? null); }}
              onClear={() => { setTxtFileName(""); setTxtFile(null); }}
              hint="Hỗ trợ file văn bản thô (.txt) bảng mã UTF-8."
              badge={txtFile ? (
                <span className="status-pill status-pill--success">
                  <CheckCircle2 size={11} /> OK
                </span>
              ) : null}
            />
          )}

          {inputMode === "paste" && (
            <div className="form-group">
              <label className="label">Nội dung văn bản</label>
              {/* Chỉ là ô để dán, không cần chừa nhiều dòng như trước (rows=6
                  + min-height mặc định của .textarea ~100px cộng dồn khiến
                  riêng chế độ này cao vượt hẳn 2 chế độ kia). Thu về 3 dòng +
                  min-height thấp hơn — vẫn kéo giãn tay được (.textarea đã có
                  sẵn resize:vertical) nếu cần dán đoạn dài. */}
              <textarea
                className="textarea"
                rows={3}
                style={{ minHeight: "4.5rem" }}
                placeholder="Dán hoặc nhập nội dung văn bản vào đây..."
                value={pasteContent}
                onChange={e => setPasteContent(e.target.value)}
              />
              <p className="form-hint">Dòng đầu tiên có chữ sẽ được dùng làm tiêu đề hiển thị.</p>
            </div>
          )}
        </div>

        <div className="d-flex items-center gap-3">
          <button type="button" className="btn btn--primary" onClick={handleSubmit} disabled={busy}>
            {busy && <span className="btn-spinner" />}
            {busy ? "Đang xử lý..." : "Xử lý và Lưu trữ"}
          </button>
          {msg && <p className={`m-0 ${statusMsgClassName}`}>{msg}</p>}
        </div>
      </div>

      {/* Danh sách văn bản đã lưu trong localStorage — .card-list/.card-row
          (cards.css), KHÔNG bọc thêm SectionCard vì panel tab ngoài cùng đã
          tự là .card rồi (xem role="tabpanel" ở Main Page) */}
      <div className="card-list">
        <div className="card-list__label">📃 Danh sách văn bản ({docs.length})</div>
        {docs.length === 0 ? (
          <p className="form-hint p-4">Chưa có văn bản nào được lưu trong bộ nhớ trình duyệt (localStorage).</p>
        ) : (
          docs.map(doc => (
            <div key={doc.id} className="card-row" onClick={() => handleView(doc)}>
              <div className="d-flex flex-col gap-1 flex-1 min-w-0">
                <p className="card-row__name m-0">{doc.title}</p>
                <div className="d-flex flex-wrap items-center gap-2 card-row__sub">
                  {sourceBadge(doc.source)}
                  <span>{peacueFormatDate(doc.createdAt)}</span>
                  <span>·</span>
                  <span>{doc.size} KB</span>
                  {doc.source === "link" && doc.url && (
                    <a href={doc.url} target="_blank" rel="noreferrer" onClick={e => e.stopPropagation()}>
                      Mở Google Doc gốc
                    </a>
                  )}
                </div>
              </div>
              <Eye size={14} className="text-muted flex-shrink-0" />
              <button
                type="button"
                className="btn-icon btn-icon--sm"
                title="Đánh dấu văn bản"
                onClick={e => { e.stopPropagation(); setEditingDoc(doc); }}
              >
                <Highlighter size={14} />
              </button>
              <button
                type="button"
                className="btn-icon btn-icon--sm btn--danger"
                title="Xóa văn bản"
                onClick={e => { e.stopPropagation(); handleDelete(doc.id); }}
              >
                <Trash2 size={14} />
              </button>
            </div>
          ))
        )}
      </div>

      {editingDoc && (
        <PeacueHighlightModal
          doc={editingDoc}
          onClose={() => setEditingDoc(null)}
          onSaved={updated => {
            setDocs(prev => [updated, ...prev.filter(d => d.id !== updated.id)]);
            setEditingDoc(null);
          }}
        />
      )}
    </div>
  );
}

/* ─── NLE Sub-tool: FCP7 → CapCut ───────────────────────────── */
function TabNleFcp7ToCapCut() {
  const { user } = useAuth();
  const [xmlFileName, setXmlFileName] = useState("");
  const [xmlFiles, setXmlFiles] = useState<FileList | null>(null);
  const [xmlReady, setXmlReady] = useState(false);

  const [projectName, setProjectName] = useState("");
  const [duration, setDuration] = useState("00:00:00:00");
  const [fps, setFps] = useState("30");
  const [tcFormat, setTcFormat] = useState("NDF");
  const [selectedRatio, setSelectedRatio] = useState<RatioOption>("16:9");
  const [resWidth, setResWidth] = useState("1920");
  const [resHeight, setResHeight] = useState("1080");

  const [mediaFolderName, setMediaFolderName] = useState("");
  const [mediaFiles, setMediaFiles] = useState<FileList | null>(null);

  // State cho Relink Modal
  const [relinkDialog, setRelinkDialog] = useState<RelinkDialog | null>(null);

  const { log, clear } = useTerminal();
  const [busy, setBusy] = useState(false);
  const [costFlash, setCostFlash] = useState<string | null>(null);

  // Đọc lướt XML trên trình duyệt để trích xuất cấu trúc thông số tự động
  const handleXmlChange = async (name: string, files?: FileList) => {
    setXmlFileName(name);
    setXmlReady(false);
    setXmlFiles(files || null);
    if (!files || files.length === 0) return;

    const file = files[0];
    try {
      const text = await file.text();
      const parser = new DOMParser();
      const xmlDoc = parser.parseFromString(text, "text/xml");
      
      if (xmlDoc.querySelector("parsererror")) {
        log("Lỗi: File XML không hợp lệ.", "error");
        return;
      }

      setXmlReady(true);
      
      // Auto-fill Tên project
      const nameNode = xmlDoc.querySelector("sequence > name");
      if (nameNode && nameNode.textContent) setProjectName(nameNode.textContent);

      // Auto-fill FPS
      let currentFps = 30;
      const tbNode = xmlDoc.querySelector("sequence > rate > timebase");
      if (tbNode && tbNode.textContent) {
        setFps(tbNode.textContent);
        currentFps = parseFloat(tbNode.textContent) || 30;
      }

      // Auto-fill DF / NDF (Nếu có thẻ ntsc = TRUE và tính chất drop frame)
      const ntscNode = xmlDoc.querySelector("sequence > rate > ntsc");
      if (ntscNode && ntscNode.textContent?.trim().toUpperCase() === "TRUE" && (currentFps === 29.97 || currentFps === 30)) {
         setTcFormat("DF");
      } else {
         setTcFormat("NDF");
      }

      // Auto-fill và quy đổi Thời lượng (Duration) từ số Khung hình -> HH:MM:SS:FF
      const durationNode = xmlDoc.querySelector("sequence > duration");
      if (durationNode && durationNode.textContent) {
        const totalFrames = parseInt(durationNode.textContent, 10);
        if (!isNaN(totalFrames) && currentFps > 0) {
          const hrs = Math.floor(totalFrames / (currentFps * 3600));
          const mins = Math.floor((totalFrames % (currentFps * 3600)) / (currentFps * 60));
          const secs = Math.floor((totalFrames % (currentFps * 60)) / currentFps);
          const frms = Math.floor(totalFrames % currentFps);
          
          const pad = (n: number) => String(n).padStart(2, "0");
          setDuration(`${pad(hrs)}:${pad(mins)}:${pad(secs)}:${pad(frms)}`);
        }
      }

      // Auto-fill Resolution
      const wNode = xmlDoc.querySelector("sequence > media > video > format > samplecharacteristics > width");
      const hNode = xmlDoc.querySelector("sequence > media > video > format > samplecharacteristics > height");
      if (wNode && hNode && wNode.textContent && hNode.textContent) {
        const w = parseInt(wNode.textContent);
        const h = parseInt(hNode.textContent);
        setResWidth(String(w));
        setResHeight(String(h));
        setSelectedRatio(guessRatio(w, h));
      }
    } catch (e) {
      log(`Lỗi đọc cấu trúc XML: ${(e as Error).message}`, "error");
    }
  };

  const handleMediaFolderChange = (name: string, files?: FileList) => {
    setMediaFolderName(name);
    if (files) {
      setMediaFiles(files);
      log(`Đã quét thư mục media: ${files.length} file.`, "info");
    }
  };

  const handleConvert = async () => {
    if (!xmlFiles || xmlFiles.length === 0) { log("Vui lòng chọn file XML!", "error"); return; }
    if (!mediaFiles || mediaFiles.length === 0) { log("Vui lòng chọn thư mục chứa file media gốc! (Bắt buộc)", "error"); return; }
    if (!user) { log("Bạn cần đăng nhập vào PeaMark trước khi convert!", "error"); return; }

    setBusy(true);
    clear();

    const xmlFile = xmlFiles[0];
    const xmlStr = await xmlFile.text();

    log("Bắt đầu chuẩn bị dữ liệu FCP7 → CapCut...", "info");

    // 1. Build initial media map
    const mediaMap = new Map<string, File>();
    Array.from(mediaFiles).forEach(f => {
      mediaMap.set(f.name.toLowerCase(), f);
    });

    // 2. Parse XML to find expected missing files
    const parser = new DOMParser();
    const xmlDoc = parser.parseFromString(xmlStr, "text/xml");
    const fileNodes = xmlDoc.querySelectorAll("file");
    const missingFiles: string[] = [];

    fileNodes.forEach(node => {
      const nameNode = node.querySelector("name");
      const pathurlNode = node.querySelector("pathurl");
      let filename = nameNode?.textContent?.trim() || "";

      if (!filename && pathurlNode?.textContent) {
        try {
          const decoded = decodeURIComponent(pathurlNode.textContent.replace(/^file:\/\/(localhost\/)?/i, ''));
          const parts = decoded.replace(/\\/g, '/').split('/');
          filename = parts[parts.length - 1];
        } catch (e) {
          // Bỏ qua lỗi URI
        }
      }

      // Chỉ lọc các file có định dạng (chứa dấu '.') để loại trừ các placeholder/dummy sequences
      if (filename && filename.includes('.')) {
        const lowerName = filename.toLowerCase();
        if (!mediaMap.has(lowerName) && !missingFiles.includes(filename)) {
          missingFiles.push(filename);
        }
      }
    });

    // 3. Xử lý Relink Modal nếu thiếu file
    if (missingFiles.length > 0) {
      log(`Thiếu ${missingFiles.length} file media. Hiện hộp thoại relink...`, "warning");
      await new Promise<void>(resolve => {
        setRelinkDialog({
          missingFiles,
          onRelink: (newFiles: FileList) => {
            for (const f of Array.from(newFiles)) {
              mediaMap.set(f.name.toLowerCase(), f);
            }
            log(`Đã relink thêm ${newFiles.length} file.`, "info");
          },
          onSkip: (fn: string) => { log(`Bỏ qua: ${fn}`, "warning"); },
          onSkipAll: () => { log("Bỏ qua tất cả file thiếu. Các clip này sẽ hiển thị offline trên CapCut.", "warning"); },
        });
        const handler = () => { resolve(); window.removeEventListener("relinkCloseFcp7", handler); };
        window.addEventListener("relinkCloseFcp7", handler);
      });
      log("Tiếp tục chuyển đổi với các file media đã có...", "info");
    }

    log("Đang đóng gói và gửi yêu cầu lên Server...", "info");

    // 4. Build final map for submission
    const finalMediaMapObj: Record<string, string> = {};
    mediaMap.forEach((f, key) => {
      finalMediaMapObj[key] = f.webkitRelativePath || f.name;
    });

    const fd = new FormData();
    fd.append("mode", "fcp7_to_capcut");
    
    // Đóng gói xmlStr thành Blob File để tránh tràn POST size
    const xmlBlob = new Blob([xmlStr], { type: "text/xml" });
    fd.append("file_data", xmlBlob, "fcp7_project.xml"); 
    
    fd.append("settings", JSON.stringify({
        project_name: projectName,
        duration: duration,
        fps: parseFloat(fps),
        tc: tcFormat,
        width: parseInt(resWidth),
        height: parseInt(resHeight)
    }));
    fd.append("media_map", JSON.stringify(finalMediaMapObj));

    const res = await apiRequest<{
      result_file: string;
      gold_deducted?: number;
      coin_deducted?: number;
      new_gold?: number;
    }>("fcp7_to_capcut.php", fd);

    if (!res.ok) {
      log(`Lỗi Server: ${res.message}`, "error");
      setBusy(false);
      return;
    }

    const data = res.data;
    log(`[Server OK] Trừ ${data.gold_deducted || 0} Gold / ${data.coin_deducted || 0} Xu. Số dư: ${data.new_gold || 0} Gold.`, "success");

    // Flash deduction badge next to convert button
    if ((data.gold_deducted || 0) + (data.coin_deducted || 0) > 0) {
      const parts: string[] = [];
      if (data.gold_deducted) parts.push(`-${data.gold_deducted} gold`);
      if (data.coin_deducted) parts.push(`-${data.coin_deducted} xu`);
      setCostFlash(parts.join(" / "));
      setTimeout(() => setCostFlash(null), 1800);
    }

    try {
      const { downloadZip } = await import("client-zip");
      const resultObj = JSON.parse(data.result_file);

      if (resultObj.draft_content) {
         if (resWidth && resHeight) {
             resultObj.draft_content.canvas_config = resultObj.draft_content.canvas_config || {};
             resultObj.draft_content.canvas_config.width = parseInt(resWidth);
             resultObj.draft_content.canvas_config.height = parseInt(resHeight);
             resultObj.draft_content.canvas_config.ratio = "original";
         }
         if (fps) resultObj.draft_content.fps = parseFloat(fps);
      }
      if (resultObj.draft_meta_info && projectName) {
         resultObj.draft_meta_info.draft_name = projectName;
      }

      const contentStr = JSON.stringify(resultObj.draft_content, null, 2);
      const metaStr = JSON.stringify(resultObj.draft_meta_info, null, 2);

      const baseName = projectName || xmlFile.name.replace(/\.xml$/i, "") || "CapCut_Converted";

      const blob = await downloadZip([
        { name: `${baseName}/draft_content.json`, input: contentStr },
        { name: `${baseName}/draft_meta_info.json`, input: metaStr },
      ]).blob();

      saveAs(blob, baseName + "_CapCut.zip");

      log("Chuyển đổi FCP7 → CapCut thành công! Đã tải file .zip.", "success");
      logUsage("NLE Convert", { mode: "fcp7_to_capcut" }, data.gold_deducted, data.coin_deducted);
    } catch (e: unknown) {
      log(`Lỗi xử lý file trả về: ${(e as Error).message}`, "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="d-flex flex-col gap-5">
      {/* Modal Relink Tích Hợp */}
      {relinkDialog && (
        <RelinkModal
          dialog={relinkDialog}
          onClose={() => {
            setRelinkDialog(null);
            window.dispatchEvent(new Event("relinkCloseFcp7"));
          }}
        />
      )}

      <div className="tool-hero" style={{ "--tool-color": "#3b82f6" } as React.CSSProperties}>
        <div className="tool-hero__badge">
          <Film size={16} />
        </div>
        <div>
          <h3 className="card__title">FCP7 (Premiere) → CapCut</h3>
          <p className="card__subtitle">
            Chọn file .xml (Premiere/Davinci/FinalCut) để chuyển sang định dạng CapCut
          </p>
        </div>
      </div>

      {/* 1. Chọn File XML */}
      <div className="form-group">
        <label className="label">1. File .XML FCP7</label>
        <div className="dropzone">
          <UploadCloud size={14} className="dropzone__icon" />
          <input
            className="dropzone__text"
            value={xmlFileName}
            placeholder="Chọn file .xml (Premiere/Davinci/FinalCut)..."
            readOnly
          />
          {xmlFileName && (
            <span className={`status-pill ${xmlReady ? "status-pill--success" : "status-pill--danger"}`}>
              {xmlReady ? <CheckCircle2 size={11} /> : <XCircle size={11} />}
              OK
            </span>
          )}
          {xmlFileName && (
            <button className="dropzone__clear" onClick={() => { setXmlFileName(""); setXmlFiles(null); setXmlReady(false); }} title="Xóa">
              <X size={13} />
            </button>
          )}
          <button className="btn btn--outline btn--sm" onClick={() => {
            const inp = document.createElement("input");
            inp.type = "file";
            inp.accept = ".xml";
            inp.onchange = async (ev) => {
              const files = (ev.target as HTMLInputElement).files;
              if (files && files.length > 0) {
                await handleXmlChange(files[0].name, files);
              }
            };
            inp.click();
          }}>
            <FolderOpen size={14} /> Chọn
          </button>
        </div>
      </div>

      {/* Panel thông số project dùng chung */}
      <ProjectInfoPanel
        projectName={projectName}
        setProjectName={setProjectName}
        durationText={duration} 
        fps={fps}
        setFps={setFps}
        tcMode={tcFormat}
        setTcMode={setTcFormat}
        selectedRatio={selectedRatio}
        setSelectedRatio={setSelectedRatio}
        resWidth={resWidth}
        setResWidth={setResWidth}
        resHeight={resHeight}
        setResHeight={setResHeight}
      />

      {/* 2. Chọn Thư mục Media */}
      <div className="form-group">
        <label className="label">2. Thư mục File Media</label>
        <div className="dropzone">
          <UploadCloud size={14} className="dropzone__icon" />
          <input
            className="dropzone__text"
            value={mediaFolderName}
            placeholder="Chọn thư mục chứa video/audio gốc..."
            readOnly
          />
          {mediaFolderName && mediaFiles && (
            <span className="status-pill status-pill--success">
              <CheckCircle2 size={11} />
              {mediaFiles.length} file
            </span>
          )}
          {mediaFolderName && (
            <button className="dropzone__clear" onClick={() => { setMediaFolderName(""); setMediaFiles(null); }} title="Xóa">
              <X size={13} />
            </button>
          )}
          <button className="btn btn--outline btn--sm" onClick={() => {
            const inp = document.createElement("input");
            inp.type = "file";
            Object.assign(inp, { webkitdirectory: true });
            inp.onchange = (ev) => {
              const files = (ev.target as HTMLInputElement).files;
              if (files && files.length > 0) {
                const name = files[0].webkitRelativePath?.split("/")[0] || files[0].name;
                handleMediaFolderChange(name, files);
              }
            };
            inp.click();
          }}>
            <FolderOpen size={14} /> Chọn
          </button>
        </div>
      </div>

      <div className="d-flex items-center gap-3">
        <button
          className="btn btn--primary"
          onClick={handleConvert}
          disabled={busy || !xmlFileName || !mediaFolderName}
        >
          {busy && <span className="btn-spinner" aria-hidden="true" />}
          {busy ? "Đang xử lý..." : "Chuyển Đổi"}
        </button>
        {costFlash && <span className="status-pill status-pill--warning animate-fade-in">{costFlash}</span>}
      </div>
    </div>
  );
}

/* ─── NLE Sub-tool: CapCut → FCP7 ───────────────────────────── */
const FPS_LIST = ["23.976", "24", "25", "29.97", "30", "50", "59.94", "60"];
const STANDARD_FPS = FPS_LIST.map(f => parseFloat(f));

function closestFps(detected: number): string {
  return FPS_LIST.reduce((a, b) =>
    Math.abs(parseFloat(b) - detected) < Math.abs(parseFloat(a) - detected) ? b : a
  );
}

function calcAspectRatio(w: number, h: number): string {
  if (!w || !h) return "—";
  const gcd = (a: number, b: number): number => b === 0 ? a : gcd(b, a % b);
  const d = gcd(w, h);
  const rw = w / d, rh = h / d;
  // Map common ratios
  if ((rw === 16 && rh === 9) || (w === 1920 && h === 1080) || (w === 3840 && h === 2160)) return "16:9";
  if ((rw === 9 && rh === 16) || (w === 1080 && h === 1920)) return "9:16";
  if (rw === rh) return "1:1";
  if ((rw === 4 && rh === 3)) return "4:3";
  if ((rw === 3 && rh === 4)) return "3:4";
  if ((rw === 21 && rh === 9)) return "21:9";
  return `${rw}:${rh}`;
}

function fmtDuration(us: number): string {
  if (!us) return "—";
  const totalSec = Math.floor(us / 1_000_000);
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const s = totalSec % 60;
  if (h > 0) return `${h}h ${m}m ${s}s`;
  if (m > 0) return `${m}m ${s}s`;
  return `${s}s`;
}

interface ProjectInfo {
  fps: string;
  tcMode: string;
  width: number | null;
  height: number | null;
  durationUs: number | null;
  draftName: string;
}

interface RelinkDialog {
  missingFiles: string[];
  onRelink: (files: FileList) => void;
  onSkip: (filename: string) => void;
  onSkipAll: () => void;
}

/** Modal hộp thoại relink khi thiếu file media */
function RelinkModal({ dialog, onClose }: { dialog: RelinkDialog; onClose: () => void }) {
  const [current, setCurrent] = useState(0);
  const relinkRef = useRef<HTMLInputElement>(null);
  const filename = dialog.missingFiles[current];

  if (!filename) { onClose(); return null; }

  return (
    <div className="modal-overlay">
      <div className="modal">
        <div className="modal__header">
          <div className="d-flex items-center gap-2">
            <AlertTriangle size={20} className="text-warning" />
            <h3 className="modal__title">
              Thiếu file media ({current + 1}/{dialog.missingFiles.length})
            </h3>
          </div>
        </div>
        <div className="modal__body">
          <p className="mt-0 mb-2 text-md text-main">
            Không tìm thấy file trong thư mục media đã chọn:
          </p>
          <div className="mb-4 p-2 px-3 rounded-lg border bg-secondary text-danger text-sm break-word">
            {filename}
          </div>
          <p className="mt-0 mb-0 text-sm text-secondary">
            Chọn thư mục khác chứa file này để relink, hoặc bỏ qua.
          </p>
        </div>
        <div className="modal__footer flex-wrap">
          <button
            className="btn btn--primary btn--sm"
            onClick={() => relinkRef.current?.click()}
          >
            <FolderOpen size={13} /> Relink thư mục...
          </button>
          <button
            className="btn btn--outline btn--sm"
            onClick={() => {
              dialog.onSkip(filename);
              if (current + 1 >= dialog.missingFiles.length) onClose();
              else setCurrent(c => c + 1);
            }}
          >Bỏ qua file này</button>
          <button
            className="btn btn--danger btn--sm"
            onClick={() => { dialog.onSkipAll(); onClose(); }}
          >Bỏ qua tất cả</button>
        </div>
        <input
          ref={relinkRef} type="file"
          className="d-none"
          {...{ webkitdirectory: "", directory: "" } as React.InputHTMLAttributes<HTMLInputElement>}
          onChange={e => {
            if (e.target.files && e.target.files.length > 0) {
              dialog.onRelink(e.target.files);
              if (current + 1 >= dialog.missingFiles.length) onClose();
              else setCurrent(c => c + 1);
            }
          }}
        />
      </div>
    </div>
  );
}

/** Thanh thông số project */
/* ─── Phần thông tin Project này có thể đã có ──────────────────────────────────
function ProjectInfoBar({ info }: { info: ProjectInfo }) {
  const ratio = info.width && info.height ? calcAspectRatio(info.width, info.height) : "—";
  const res = info.width && info.height ? `${info.width}×${info.height}` : "—";
  const dur = info.durationUs ? fmtDuration(info.durationUs) : "—";
  const chips = [
    { label: "FPS", val: info.fps },
    { label: "Timecode", val: info.tcMode },
    { label: "Độ phân giải", val: res },
    { label: "Ratio", val: ratio },
    { label: "Thời lượng", val: dur },
    ...(info.draftName ? [{ label: "Tên project", val: info.draftName }] : []),
  ];
  return (
    <div className="d-flex flex-wrap gap-2 p-3 bg-secondary border rounded-lg">
      {chips.map(c => (
        <div key={c.label} className="d-flex flex-col gap-1 py-1 px-3 border rounded-md bg-primary">
          <span className="text-xs font-bold text-secondary uppercase tracking-wide">{c.label}</span>
          <span className="text-md font-bold text-main">{c.val}</span>
        </div>
      ))}
    </div>
  );
}
 */

const RATIO_OPTIONS = ["16:9", "9:16", "1:1", "4:3", "3:4", "21:9", "Custom"] as const;
type RatioOption = typeof RATIO_OPTIONS[number];

const RESOLUTION_BY_RATIO: Record<Exclude<RatioOption, "Custom">, { label: string; w: number; h: number }[]> = {
  "16:9":  [{ label: "1280×720 (HD)",    w: 1280, h: 720  }, { label: "1920×1080 (FHD)", w: 1920, h: 1080 }, { label: "2560×1440 (QHD)", w: 2560, h: 1440 }, { label: "3840×2160 (4K)",  w: 3840, h: 2160 }],
  "9:16":  [{ label: "720×1280",          w: 720,  h: 1280 }, { label: "1080×1920 (FHD)", w: 1080, h: 1920 }, { label: "1440×2560 (QHD)", w: 1440, h: 2560 }, { label: "2160×3840 (4K)",  w: 2160, h: 3840 }],
  "1:1":   [{ label: "1080×1080",         w: 1080, h: 1080 }, { label: "1440×1440",       w: 1440, h: 1440 }, { label: "2160×2160 (4K)",  w: 2160, h: 2160 }],
  "4:3":   [{ label: "1440×1080",         w: 1440, h: 1080 }, { label: "1920×1440",       w: 1920, h: 1440 }, { label: "2880×2160 (4K)",  w: 2880, h: 2160 }],
  "3:4":   [{ label: "1080×1440",         w: 1080, h: 1440 }, { label: "1440×1920",       w: 1440, h: 1920 }, { label: "2160×2880 (4K)",  w: 2160, h: 2880 }],
  "21:9":  [{ label: "2560×1080 (UW-FHD)", w: 2560, h: 1080 }, { label: "3440×1440 (UW-QHD)", w: 3440, h: 1440 }, { label: "5120×2160 (UW-4K)", w: 5120, h: 2160 }],
};

/** Suy ra ratio từ W, H */
function guessRatio(w: number, h: number): RatioOption {
  if (!w || !h) return "16:9";
  const r = calcAspectRatio(w, h);
  if (RATIO_OPTIONS.includes(r as RatioOption)) return r as RatioOption;
  return "Custom";
}

function TabNleCapCutToFcp7() {
  const { user } = useAuth();
  const [fps, setFps] = useState("30");
  const [tcMode, setTcMode] = useState("NDF");
  const [selectedRatio, setSelectedRatio] = useState<RatioOption>("16:9");
  const [resWidth, setResWidth] = useState<string>("1920");
  const [resHeight, setResHeight] = useState<string>("1080");
  const [projectName, setProjectName] = useState<string>("");
  const [folderName, setFolderName] = useState("");
  const [folderFiles, setFolderFiles] = useState<FileList | null>(null);
  const [jsonFound, setJsonFound] = useState<{ content: boolean; meta: boolean }>({ content: false, meta: false });
  const jsonReady = jsonFound.content && jsonFound.meta;
  const [projectInfo, setProjectInfo] = useState<ProjectInfo | null>(null);
  const [mediaFolderName, setMediaFolderName] = useState("");
  const [mediaFiles, setMediaFiles] = useState<FileList | null>(null);
  const [relinkDialog, setRelinkDialog] = useState<RelinkDialog | null>(null);
  const { entries, log, clear } = useTerminal();
  const [busy, setBusy] = useState(false);
  const [costFlash, setCostFlash] = useState<string | null>(null);

  // Quét thư mục CapCut: chỉ lọc JSON nằm ngay TẠI THƯ MỤC GỐC
  const handleFolderChange = async (name: string, files?: FileList) => {
    setFolderName(name);
    setProjectInfo(null);
    setJsonFound({ content: false, meta: false });
    if (!files) return;

    // LỌC: Chỉ lấy các file .json có webkitRelativePath độ sâu = 2 (tức là nằm ngay thư mục ngoài cùng)
    const jsonFiles = Array.from(files).filter(f => {
      const isRoot = f.webkitRelativePath ? f.webkitRelativePath.split('/').length === 2 : true;
      return isRoot && f.name.toLowerCase().endsWith(".json");
    });

    setFolderFiles(files); // Vẫn lưu FileList gốc nhưng chỉ parse JSON ở root

    let meta: Record<string, unknown> | null = null;
    let content: Record<string, unknown> | null = null;
    
    for (const f of jsonFiles) {
      if (f.name === "draft_meta_info.json") {
        try { meta = JSON.parse(await f.text()); } catch {}
      }
      if (f.name === "draft_content.json") {
        try { content = JSON.parse(await f.text()); } catch {}
      }
    }

    setJsonFound({ content: !!content, meta: !!meta });

    if (meta || content) {
      const src = { ...(content || {}), ...(meta || {}) } as Record<string, unknown>;

      // FPS
      let detectedFps = 30.0;
      for (const k of ["fps", "frameRate", "frame_rate", "timelineFps", "timeline_fps"]) {
        if (src[k] !== undefined) { detectedFps = parseFloat(String(src[k])); break; }
      }
      const closest = closestFps(detectedFps);
      setFps(closest);

      // Timecode
      const isDF = Boolean((content as Record<string, unknown>)?.is_drop_frame_timecode);
      setTcMode(isDF ? "DF" : "NDF");

      // Độ phân giải
      let w: number | null = null, h: number | null = null;
      if (content) {
        const c = content as Record<string, unknown>;
        w = (c.canvas_config as Record<string, unknown>)?.width as number
          ?? c.width as number
          ?? c.resolution_width as number
          ?? null;
        h = (c.canvas_config as Record<string, unknown>)?.height as number
          ?? c.height as number
          ?? c.resolution_height as number
          ?? null;
      }

      // Thời lượng
      let durUs: number | null = null;
      if (content) {
        const c = content as Record<string, unknown>;
        durUs = c.duration as number ?? null;
      }

      const draftName = (meta as Record<string, unknown>)?.draft_name as string ?? "";

      setProjectInfo({ fps: closest, tcMode: isDF ? "DF" : "NDF", width: w, height: h, durationUs: durUs, draftName });
      if (w && h) {
        const ratio = guessRatio(w, h);
        setSelectedRatio(ratio);
        setResWidth(String(w));
        setResHeight(String(h));
      } else {
        setResWidth("1920");
        setResHeight("1080");
        setSelectedRatio("16:9");
      }
      setProjectName(draftName || "");
      log(`Đọc Project CapCut: FPS ${closest} / ${isDF ? "DF" : "NDF"}${w ? ` / ${w}×${h}` : ""}${durUs ? ` / ${fmtDuration(durUs)}` : ""}`, "info");
    } else {
      // Báo lỗi cho user nếu họ chọn thư mục cha chứa nhiều project
      log("⚠️ Không tìm thấy draft_content.json tại thư mục này. Vui lòng chọn ĐÚNG thư mục của 1 Project cụ thể (không chọn thư mục lớn chứa nhiều project).", "warning");
    }
  };

  // Chọn thư mục media gốc (quét toàn bộ thư mục)
  const handleMediaFolderChange = (name: string, files?: FileList) => {
    setMediaFolderName(name);
    if (files) {
      setMediaFiles(files);
      log(`Đã quét thư mục media: ${files.length} file.`, "info");
    }
  };

  const handleConvert = async () => {
    if (!folderFiles || folderFiles.length === 0) {
      log("Vui lòng chọn thư mục Project CapCut!", "error"); return;
    }
    if (!mediaFiles || mediaFiles.length === 0) {
      log("Vui lòng chọn thư mục chứa file media gốc! (Bắt buộc)", "error"); return;
    }
    if (!user) { log("Bạn cần đăng nhập vào PeaMark trước khi convert!", "error"); return; }

    setBusy(true);
    clear();
    log("Bắt đầu chuẩn bị dữ liệu CapCut → FCP7...", "info");

    // ĐỒNG BỘ: Chỉ đọc file JSON nằm ở root của thư mục đã chọn
    const jsonFiles = Array.from(folderFiles).filter(f => {
      const isRoot = f.webkitRelativePath ? f.webkitRelativePath.split('/').length === 2 : true;
      return isRoot && f.name.toLowerCase().endsWith(".json");
    });
    
    let meta: Record<string, unknown> | null = null;
    let content: Record<string, unknown> | null = null;
    for (const f of jsonFiles) {
      if (f.name === "draft_meta_info.json") meta = JSON.parse(await f.text());
      if (f.name === "draft_content.json") content = JSON.parse(await f.text());
    }
    if (!meta || !content) {
      log("Không tìm thấy draft_meta_info.json hoặc draft_content.json hợp lệ! Hãy kiểm tra lại thư mục.", "error");
      setBusy(false); return;
    }
    log("Đã đọc xong cấu trúc CapCut Project.", "success");

    // Build media map từ thư mục đã quét
    const mediaMap = new Map<string, File>();
    for (const f of Array.from(mediaFiles)) {
      mediaMap.set(f.name.toLowerCase(), f);
    }
    log(`Thư mục media: ${mediaFiles.length} file sẵn sàng.`, "info");

    // Xác định các file bị thiếu
    const materials = (content.materials || {}) as Record<string, unknown[]>;
    const allMats = [
      ...((materials.videos || []) as Array<Record<string, unknown>>),
      ...((materials.audios || []) as Array<Record<string, unknown>>),
    ];

    const missingFiles: string[] = [];
    for (const m of allMats) {
      const orig_path = String(m.path || m.media_path || m.file_path || m.filePath || m.production_path || m.local_path || "");
      const parts = orig_path.replace(/\\/g, "/").split("/");
      const filename = parts[parts.length - 1];
      if (filename && !mediaMap.has(filename.toLowerCase())) {
        if (!missingFiles.includes(filename)) missingFiles.push(filename);
      }
    }

    // Nếu thiếu file, hiện dialog relink
    if (missingFiles.length > 0) {
      log(`Thiếu ${missingFiles.length} file media. Hiện hộp thoại relink...`, "warning");
      await new Promise<void>(resolve => {
        setRelinkDialog({
          missingFiles,
          onRelink: (newFiles: FileList) => {
            for (const f of Array.from(newFiles)) {
              mediaMap.set(f.name.toLowerCase(), f);
            }
            log(`Đã relink thêm ${newFiles.length} file.`, "info");
          },
          onSkip: (fn: string) => { log(`Bỏ qua: ${fn}`, "warning"); },
          onSkipAll: () => { log("Bỏ qua tất cả file thiếu. Timecode sẽ là mặc định.", "warning"); },
        });
        // Chờ modal đóng (relink, bỏ qua từng file, hoặc bỏ qua tất cả)
        // rồi tiếp tục convert — KHÔNG dừng task
        const handler = () => { resolve(); window.removeEventListener("relinkClose", handler); };
        window.addEventListener("relinkClose", handler);
      });
      log("Tiếp tục chuyển đổi với các file media đã có...", "info");
      // Tiếp tục xuống — không return, không setBusy(false) ở đây
    }

    // Trích xuất Timecode từ media map đã có (sau relink nếu cần)
    const timecode_map: Record<string, { tc: string; fps: string; resolved_path: string; src_tc: string; src_fps: string }> = {};
    const materialsForTC = (content.materials || {}) as Record<string, unknown[]>;
    const allMatsForTC = [
      ...((materialsForTC.videos || []) as Array<Record<string, unknown>>),
      ...((materialsForTC.audios || []) as Array<Record<string, unknown>>),
    ];

    log(`Quét Timecode cho ${allMatsForTC.length} materials...`, "info");
    let processed = 0;
    for (const m of allMatsForTC) {
      const mat_id = String(m.id || m.material_id || "");
      const orig_path = String(m.path || m.media_path || m.file_path || m.filePath || m.production_path || m.local_path || "");
      const parts = orig_path.replace(/\\\\/g, "/").replace(/\\/g, "/").split("/");
      const filename = parts[parts.length - 1];

      let tc = "01:00:00:00";
      let fps_s = "0";
      let src_tc = "default";
      let src_fps = "unknown";

      if (filename && mediaMap.has(filename.toLowerCase())) {
        try {
          const file = mediaMap.get(filename.toLowerCase())!;
          const info = await extractMeta(file);
          if (info.tc_start) { tc = info.tc_start; src_tc = "sony_metadata_extractor"; }
          if (info.tcFps) { fps_s = info.tcFps; src_fps = "sony_metadata_extractor"; }
          else if (info.formatFps) {
            fps_s = parseFloat(info.formatFps).toFixed(3).replace(/\.?0+$/, "");
            src_fps = "sony_metadata_extractor";
          }
        } catch (e) {
          console.warn("Lỗi đọc timecode:", filename, e);
        }
      }

      timecode_map[mat_id] = { tc, fps: fps_s, resolved_path: orig_path, src_tc, src_fps };
      processed++;
      if (processed % 10 === 0 || processed === allMatsForTC.length) {
        log(`Đã trích xuất Timecode ${processed}/${allMatsForTC.length} materials...`, "info");
      }
    }

    // Chỉ lấy dữ liệu từ state hiện tại do user đã confirm/edit
    const cc_payload = {
      meta,
      content,
      timecode_map,
      settings: {
        project_name: projectName || projectInfo?.draftName || folderName,
        fps: parseFloat(fps), // Dùng thẳng state 'fps', parse ra số float
        df_ndf: tcMode,       // Dùng thẳng state 'tcMode'
        ...(resWidth && resHeight ? { width: parseInt(resWidth), height: parseInt(resHeight) } : {}),
      },
    };

    log("Đang đóng gói và gửi yêu cầu lên Server...", "info");

    const fd = new FormData();
    fd.append("mode", "capcut_to_fcp7");

    // Thay vì gửi String trực tiếp, ta bọc nó vào một Blob (File giả lập)
    const payloadStr = JSON.stringify(cc_payload);
    const payloadBlob = new Blob([payloadStr], { type: "application/json" });
    
    // Gửi dưới dạng File đính kèm tên là "capcut_payload.json"
    fd.append("file_data", payloadBlob, "capcut_payload.json");

    const res = await apiRequest<{
      result_file: string;
      gold_deducted?: number;
      coin_deducted?: number;
      new_gold?: number;
    }>("capcut_to_fcp7.php", fd);

    if (!res.ok) {
      log(`Lỗi Server: ${res.message}`, "error");
      setBusy(false); return;
    }

    const data = res.data;
    log(`[Server OK] Trừ ${data.gold_deducted || 0} Gold / ${data.coin_deducted || 0} Xu. Số dư: ${data.new_gold || 0} Gold.`, "success");

    // Flash deduction badge next to convert button
    if ((data.gold_deducted || 0) + (data.coin_deducted || 0) > 0) {
      const parts: string[] = [];
      if (data.gold_deducted) parts.push(`-${data.gold_deducted} gold`);
      if (data.coin_deducted) parts.push(`-${data.coin_deducted} xu`);
      setCostFlash(parts.join(" / "));
      setTimeout(() => setCostFlash(null), 1800);
    }

    // YÊU CẦU: Tên file xuất ra bằng đúng tên thư mục CapCut (nếu không có thì fallback)
    const downloadFileName = folderName || "CapCut_Converted";
    const blob = new Blob([data.result_file], { type: "text/xml" });
    saveAs(blob, downloadFileName + ".xml");
    
    log("Chuyển đổi CapCut → FCP7 thành công! Đã tải file .xml.", "success");
    logUsage("NLE Convert", { mode: "capcut_to_fcp7" }, data.gold_deducted, data.coin_deducted);

    setBusy(false);
  };

  return (
    <div className="d-flex flex-col gap-5">
      {/* Relink modal */}
      {relinkDialog && (
        <RelinkModal
          dialog={relinkDialog}
          onClose={() => {
            setRelinkDialog(null);
            window.dispatchEvent(new Event("relinkClose"));
          }}
        />
      )}

      <div className="tool-hero" style={{ "--tool-color": "#ef4444" } as React.CSSProperties}>
        <div className="tool-hero__badge">
          <Film size={16} />
        </div>
        <div>
          <h3 className="card__title">CapCut → FCP7 (Premiere)</h3>
          <p className="card__subtitle">
            Chọn thư mục Project CapCut để chuyển sang .xml Premiere/Davinci/FinalCut
          </p>
        </div>
      </div>

      {/* 1. Thư mục CapCut + badge trạng thái JSON inline (1 checkbox duy nhất) */}
      <div className="form-group">
        <label className="label">1. Thư mục Project CapCut</label>
        <div
          className="dropzone"
        >
          <UploadCloud size={14} className="dropzone__icon" />
          <input
            className="dropzone__text"
            value={folderName}
            placeholder="Chọn thư mục project Capcut..."
            readOnly
          />
          {/* Checkbox trạng thái JSON — nằm bên trái nút X và Chọn */}
          {folderName && (
            <span className={`status-pill ${jsonReady ? "status-pill--success" : "status-pill--danger"}`}>
              {jsonReady ? <CheckCircle2 size={11} /> : <XCircle size={11} />}
              OK
            </span>
          )}
          {folderName && (
            <button className="dropzone__clear" onClick={() => { setFolderName(""); setFolderFiles(null); setProjectInfo(null); setJsonFound({ content: false, meta: false }); setResWidth("1920"); setResHeight("1080"); setSelectedRatio("16:9"); setProjectName(""); }} title="Xóa">
              <X size={13} />
            </button>
          )}
          <button className="btn btn--outline btn--sm" onClick={() => {
            const inp = document.createElement("input");
            inp.type = "file";
            Object.assign(inp, { webkitdirectory: true });
            inp.onchange = async (ev) => {
              const files = (ev.target as HTMLInputElement).files;
              if (files && files.length > 0) {
                const name = files[0].webkitRelativePath?.split("/")[0] || files[0].name;
                await handleFolderChange(name, files);
              }
            };
            inp.click();
          }}>
            <FolderOpen size={14} /> Chọn
          </button>
        </div>
      </div>

      {/* Panel thông số project dùng chung */}
      <ProjectInfoPanel
        projectName={projectName}
        setProjectName={setProjectName}
        // Ở CapCut, thời lượng lưu dưới dạng số (microseconds) trong projectInfo, nên cần format lại
        durationText={projectInfo?.durationUs ? fmtDuration(projectInfo.durationUs) : "—"}
        fps={fps}
        setFps={setFps}
        tcMode={tcMode}
        setTcMode={setTcMode}
        selectedRatio={selectedRatio}
        setSelectedRatio={setSelectedRatio}
        resWidth={resWidth}
        setResWidth={setResWidth}
        resHeight={resHeight}
        setResHeight={setResHeight}
      />

      {/* 2. Thư mục media gốc */}
      <div className="form-group">
        <label className="label">2. Thư mục File Media</label>
        <div className="dropzone">
          <UploadCloud size={14} className="dropzone__icon" />
          <input
            className="dropzone__text"
            value={mediaFolderName}
            placeholder="Chọn thư mục chứa video/audio gốc..."
            readOnly
          />
          {/* Badge thông báo số lượng file Media (Nằm trái nút X) */}
          {mediaFolderName && mediaFiles && (
            <span className="status-pill status-pill--success">
              <CheckCircle2 size={11} />
              {mediaFiles.length} file
            </span>
          )}
          {mediaFolderName && (
            <button className="dropzone__clear" onClick={() => { setMediaFolderName(""); setMediaFiles(null); }} title="Xóa">
              <X size={13} />
            </button>
          )}
          <button className="btn btn--outline btn--sm" onClick={() => {
            const inp = document.createElement("input");
            inp.type = "file";
            Object.assign(inp, { webkitdirectory: true });
            inp.onchange = (ev) => {
              const files = (ev.target as HTMLInputElement).files;
              if (files && files.length > 0) {
                const name = files[0].webkitRelativePath?.split("/")[0] || files[0].name;
                handleMediaFolderChange(name, files);
              }
            };
            inp.click();
          }}>
            <FolderOpen size={14} /> Chọn
          </button>
        </div>
      </div>

      <div className="d-flex items-center gap-3">
        <button
          className="btn btn--primary"
          type="button"
          onClick={handleConvert}
          disabled={!folderName || !mediaFolderName || busy}
        >
          {busy && <span className="btn-spinner" />}
          {busy ? "Đang xử lý..." : "Chuyển Đổi"}
        </button>
        {costFlash && <span className="status-pill status-pill--warning animate-fade-in">{costFlash}</span>}
      </div>
    </div>
  );
}

// HOOK lấy config COST giá tiền
function useAppCosts() {
  const [costs, setCosts] = useState<Record<string, number>>({});
  
  useEffect(() => {
    // Gọi trực tiếp đến file json hoặc tạo 1 API endpoint /app-api/get_config.php trả về json
    fetch(`${APP_API_BASE}/app_config.json`)
      .then(res => res.json())
      .then(data => {
        if (data && data.costs) {
          setCosts(data.costs);
        }
      })
      .catch(err => console.error("Không thể tải cấu hình giá:", err));
  }, []);

  return costs;
}

/* ─── Tab: NLE Convert (wrapper with nested routes) ─────────── */
function TabNle() {
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const nleSlugMatch = pathname.match(/\/tools\/(fcp7-to-capcut|capcut-to-fcp7)/);
  const activeTool = (nleSlugMatch?.[1] || "capcut-to-fcp7") as NleSlug;

  // Gọi Hook
  const dynamicCosts = useAppCosts();

  return (
    <div className="d-flex flex-col gap-5">
      <div className="subtab-bar">
        {NLE_TOOLS.map(t => {
          // Tách key tự động dựa trên slug
          const configKey = t.slug === "capcut-to-fcp7" ? "nle_c2f" : "nle_f2c";
          
          // Lấy giá trị tương ứng từ server, nếu không có thì lấy mặc định
          const displayCost = dynamicCosts[configKey] ?? t.cost;
          
          return (
            <button
              key={t.slug}
              className={`subtab-btn ${activeTool === t.slug ? "is-active" : ""}`}
              style={{ "--accent": t.color } as React.CSSProperties}
              onClick={() => navigate(`/tools/${t.slug}`, { replace: true })}
            >
              <Film size={13} />
              {t.labelVI}
              <span className="status-pill status-pill--gold">{displayCost} gold</span>
            </button>
          )
        })}
      </div>
      
      {/* Render sub-tool based on slug */}
      <div key={activeTool}>
        {activeTool === "fcp7-to-capcut" && <TabNleFcp7ToCapCut />}
        {activeTool === "capcut-to-fcp7" && <TabNleCapCutToFcp7 />}
      </div>
    </div>
  );
}


type FilterLogEntry = { time: string; message: string; type: "normal" | "info" | "success" | "error" | "warning" };

function useFilterTerminal() {
  const [terminal, setTerminal] = useState<FilterLogEntry[]>([]);
  const log = useCallback((message: string, type: FilterLogEntry["type"] = "normal") => {
    const time = new Date().toLocaleTimeString("vi-VN");
    setTerminal(p => [...p, { time, message, type }]);
  }, []);
  const clear = useCallback(() => setTerminal([]), []);
  return { terminal, log, clear };
}

function FilterTerminalBox({ entries }: { entries: FilterLogEntry[] }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (ref.current) ref.current.scrollTop = ref.current.scrollHeight;
  }, [entries]);

  if (entries.length === 0) return null;

  return (
    <div className="console-box" ref={ref}>
      {entries.map((e, i) => (
        <div key={i} className={`console-box__line${e.type !== "normal" ? ` console-box__line--${e.type}` : ""}`}>
          <span className="console-box__time">[{e.time}]</span>{" "}{e.message}
        </div>
      ))}
    </div>
  );
}


/* ─── Tab: Lọc File ─────────────────────────────────────────── */
function TabFilter() {
  const { user } = useAuth();
  const { terminal: term, log: tlog, clear: tclear } = useFilterTerminal();

  /* ── Extension state ── */
  const [exts, setExts] = useState<Record<string, boolean>>({
    ".ARW": false, ".CR2": false, ".JPG": true, ".PNG": false, ".MP4": false,
  });
  const [customExt, setCustomExt] = useState("");
  const toggleExt = (e: string) => setExts(p => ({ ...p, [e]: !p[e] }));

  const getActiveExts = (): string[] => {
    const list = Object.entries(exts)
      .filter(([, v]) => v)
      .map(([k]) => k.toUpperCase());
    if (customExt.trim()) {
      for (const cp of customExt.split(/[,\s]+/)) {
        if (cp) list.push((cp.startsWith(".") ? cp : "." + cp).toUpperCase());
      }
    }
    return list;
  };

  /* ── RAW source files (thư mục gốc) ── */
  const [rawFolderName, setRawFolderName] = useState("");
  const [rawFiles, setRawFiles] = useState<FileList | null>(null);

  /* ── Build list state ── */
  const [buildListLog, setBuildListLog] = useState("");

  /* ── Smart sync state ── */
  const [busy, setBusy] = useState(false);
  const [matchResult, setMatchResult] = useState<MatchResult | null>(null);

  /* ── Helpers ── */
  const RAW_EXTS = new Set([
    ".ARW", ".CR2", ".CR3", ".NEF", ".NRW", ".RAF", ".ORF", ".RW2",
    ".DNG", ".SRF", ".SR2", ".SRW", ".X3F", ".3FR", ".MOS", ".IIQ",
    ".GPR", ".R3D", ".BRAW", ".CRW",
  ]);

  function extractBaseStem(fname: string): string {
    const stem = fname.replace(/\.[^.]+$/, "").toLowerCase();
    return stem.replace(/_(\d{1,2}|edit|final|retouch|v\d)$/i, "");
  }

  function getMatchScore(reqStem: string, rawStem: string): number {
    if (reqStem === rawStem) return 100;
    const reqNums = reqStem.match(/\d+/g) || [];
    const rawNums = rawStem.match(/\d+/g) || [];
    const reqN = reqNums[reqNums.length - 1] ?? "";
    const rawN = rawNums[rawNums.length - 1] ?? "";
    if (!reqN || !rawN) return 0;
    if (reqN === rawN) {
      const lenDiff = Math.abs(reqStem.length - rawStem.length);
      return 80 - lenDiff * 0.1;
    }
    if (reqN.length >= 2 && rawN.endsWith(reqN)) {
      const lenDiff = Math.abs(reqStem.length - rawStem.length);
      return 50 - lenDiff * 0.1;
    }
    return 0;
  }

  /* ════════════════════════════════════════════════════════
     1. TẠO DANH SÁCH FILE (.TXT)
     Port từ: run_build_list()
     Web thay thế: Đọc FileList từ webkitdirectory, lọc theo ext,
     xuất file .txt để download.
  ════════════════════════════════════════════════════════ */
  const handleBuildList = () => {
    if (!rawFiles || rawFiles.length === 0) {
      setBuildListLog("⚠️ Chưa chọn thư mục. Hãy upload thư mục ở trên.");
      return;
    }
    const activeExts = getActiveExts();
    if (activeExts.length === 0) {
      setBuildListLog("⚠️ Chưa chọn định dạng file nào.");
      return;
    }

    const matched: string[] = [];
    for (let i = 0; i < rawFiles.length; i++) {
      const f = rawFiles[i];
      const fname = f.name;
      const ext = ("." + fname.split(".").pop()).toUpperCase();
      if (activeExts.includes(ext)) matched.push(fname);
    }

    if (matched.length === 0) {
      setBuildListLog(`⚠️ Không tìm thấy file nào với định dạng: ${activeExts.join(", ")}`);
      return;
    }

    // Xuất .txt để download
    const content = matched.join("\n");
    const blob = new Blob([content], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${rawFolderName || "filelist"}.txt`;
    a.click();
    URL.revokeObjectURL(url);

    setBuildListLog(`✅ Tạo thành công: ${matched.length} file\n${matched.slice(0, 10).join("\n")}${matched.length > 10 ? `\n... và ${matched.length - 10} file khác` : ""}`);
    logUsage("Build List (web)", { folder: rawFolderName, count: matched.length, exts: activeExts });
  };

  /* ════════════════════════════════════════════════════════
     2. LỌC RAW THÔNG MINH — logic chung
     Port từ: _execute_smart_sync()
  ════════════════════════════════════════════════════════ */
  interface MatchResult {
    matched: string[];
    errors: Array<{ req: string; conflicts: string[] }>;
    totalRaw: number;
  }

  async function runSmartSync(
    mode: "folder" | "txt" | "image",
    getRequests: () => Promise<string[]>
  ) {
    if (!user) { tlog("⚠️ Bạn cần đăng nhập để sử dụng tính năng này.", "warning"); return; }
    if (!rawFiles || rawFiles.length === 0) {
      tlog("⚠️ Chưa upload thư mục RAW gốc.", "warning"); return;
    }
    const activeExts = mode !== "txt" ? getActiveExts() : [];
    if (mode !== "txt" && activeExts.length === 0) {
      tlog("⚠️ Chưa chọn định dạng file tham chiếu.", "warning"); return;
    }

    setBusy(true);
    setMatchResult(null);
    tclear();
    tlog(`▶ Bắt đầu lọc RAW (${mode})...`, "info");

    // Bước 1: Thu thập available RAW files
    const availableRaws: Record<string, string> = {}; // stem_lower → fname
    for (let i = 0; i < rawFiles.length; i++) {
      const f = rawFiles[i];
      const ext = ("." + f.name.split(".").pop()).toUpperCase();
      if (RAW_EXTS.has(ext)) {
        availableRaws[f.name.toLowerCase().replace(/\.[^.]+$/, "")] = f.name;
      }
    }
    const rawCount = Object.keys(availableRaws).length;
    tlog(`📂 Tìm thấy ${rawCount} file RAW trong thư mục gốc.`, "normal");

    if (rawCount === 0) {
      tlog("❌ Không tìm thấy file RAW nào. Kiểm tra lại thư mục.", "error");
      setBusy(false); return;
    }

    // Bước 2: Thu thập yêu cầu
    let clientRequests: string[] = [];
    try {
      clientRequests = await getRequests();
    } catch (e: unknown) {
      tlog("❌ Lỗi khi đọc nguồn tham chiếu: " + (e as Error).message, "error");
      setBusy(false); return;
    }

    if (clientRequests.length === 0) {
      tlog("❌ Không tìm thấy yêu cầu lọc nào hợp lệ.", "error");
      setBusy(false); return;
    }

    const uniqueReqs = [...new Set(clientRequests.map(r => r.toLowerCase()))];
    tlog(`🔍 ${uniqueReqs.length} yêu cầu duy nhất cần khớp...`, "info");

    // Bước 3: Matching + Scoring
    const validCands = new Set<string>();
    const errorReport: Array<{ req: string; conflicts: string[] }> = [];

    for (const req of uniqueReqs) {
      const scored: Array<{ score: number; rawName: string }> = [];
      for (const rawStem of Object.keys(availableRaws)) {
        const score = getMatchScore(req, rawStem);
        if (score > 0) scored.push({ score, rawName: availableRaws[rawStem] });
      }
      scored.sort((a, b) => b.score - a.score);

      if (scored.length === 0) {
        errorReport.push({ req, conflicts: [] });
      } else if (scored.length === 1) {
        validCands.add(scored[0].rawName);
      } else {
        const top1 = scored[0].score, top2 = scored[1].score;
        if (top1 > top2) {
          validCands.add(scored[0].rawName);
        } else {
          errorReport.push({ req, conflicts: scored.filter(s => s.score === top1).map(s => s.rawName) });
        }
      }
    }

    const matchedList = [...validCands];
    tlog(`✅ Khớp được: ${matchedList.length} file RAW`, "success");
    if (errorReport.length > 0) {
      tlog(`⚠️ ${errorReport.length} trường hợp lỗi/trùng lặp (xem báo cáo phía dưới).`, "warning");
    }

    setMatchResult({ matched: matchedList, errors: errorReport, totalRaw: rawCount });
    logUsage("Smart Sync (web)", { mode, matched: matchedList.length, errors: errorReport.length });
    setBusy(false);
  }

  /* ── 2a. Lọc theo thư mục (upload thư mục ảnh đã chọn) ── */
  const [refFolderName, setRefFolderName] = useState("");
  const [refFiles, setRefFiles] = useState<FileList | null>(null);

  const handleSyncFolder = async () => {
    if (!refFiles || refFiles.length === 0) {
      tlog("⚠️ Chưa upload thư mục ảnh tham chiếu. Hãy chọn ở ô 'Thư mục tham chiếu' bên dưới.", "warning");
      return;
    }
    await runSmartSync("folder", async () => {
      const reqs: string[] = [];
      const activeExts = getActiveExts();
      for (let i = 0; i < refFiles.length; i++) {
        const f = refFiles[i];
        const ext = ("." + f.name.split(".").pop()).toUpperCase();
        if (activeExts.includes(ext)) {
          reqs.push(extractBaseStem(f.name));
        }
      }
      return reqs;
    });
  };

  /* ── 2b. Lọc theo file TXT ── */
  const [txtFile, setTxtFile] = useState("");
  const [txtFileObj, setTxtFileObj] = useState<File | null>(null);

  const handleSyncTxt = async () => {
    if (!txtFileObj) {
      tlog("⚠️ Chưa chọn file .txt tham chiếu.", "warning"); return;
    }
    await runSmartSync("txt", async () => {
      const text = await txtFileObj.text();
      const reqs: string[] = [];
      for (const line of text.split("\n")) {
        const words = line.match(/[a-zA-Z0-9_-]*\d+[a-zA-Z0-9_-]*/g) || [];
        reqs.push(...words);
      }
      return reqs;
    });
  };

  /* ── 2c. Tự động quét (dùng lại thư mục RAW gốc để tìm ảnh JPG/PNG...) ── */
  const handleSyncAuto = async () => {
    if (!rawFiles || rawFiles.length === 0) {
      tlog("⚠️ Chưa upload thư mục. Hãy upload thư mục RAW gốc ở trên.", "warning"); return;
    }
    await runSmartSync("image", async () => {
      const activeExts = getActiveExts();
      const reqs: string[] = [];
      for (let i = 0; i < rawFiles.length; i++) {
        const f = rawFiles[i];
        const ext = ("." + f.name.split(".").pop()).toUpperCase();
        if (activeExts.includes(ext)) {
          reqs.push(extractBaseStem(f.name));
        }
      }
      return reqs;
    });
  };

  /* ── Xuất kết quả ── */
  const handleExportMatched = () => {
    if (!matchResult) return;
    const content = matchResult.matched.join("\n");
    const blob = new Blob([content], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url; a.download = "RAW_Can_Giu.txt"; a.click();
    URL.revokeObjectURL(url);
  };

  const handleExportReport = () => {
    if (!matchResult || matchResult.errors.length === 0) return;
    const lines = ["DANH SÁCH FILE LỖI / TRÙNG LẶP / KHÔNG TÌM THẤY", "=".repeat(60), ""];
    for (const { req, conflicts } of matchResult.errors) {
      if (conflicts.length === 0) {
        lines.push(`[Không tìm thấy] Yêu cầu: ${req}`);
      } else {
        lines.push(`[BỊ TRÙNG TÊN] Yêu cầu: ${req} → khớp ${conflicts.length} file:`);
        for (const c of conflicts) lines.push(`   --> ${c}`);
      }
      lines.push("-".repeat(60));
    }
    const blob = new Blob([lines.join("\n")], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url; a.download = "Danh_sach_kiem_tra_lai.txt"; a.click();
    URL.revokeObjectURL(url);
  };

  /* ── Render ── */
  return (
    <div className="d-flex flex-col gap-5">

      {/* Thư mục RAW gốc */}
      <PathInput
        label="📂 Thư mục RAW gốc"
        placeholder="Kéo thả hoặc chọn thư mục chứa file RAW..."
        value={rawFolderName}
        directory
        multiple
        onChange={(name, files) => { setRawFolderName(name); setRawFiles(files ?? null); setMatchResult(null); tclear(); }}
        onClear={() => { setRawFolderName(""); setRawFiles(null); setMatchResult(null); tclear(); }}
        hint="Upload toàn bộ thư mục chứa RAW. Trình duyệt chỉ đọc tên file, không đọc nội dung."
        badge={
          rawFiles ? (
            <span className="status-pill status-pill--success">
              <CheckCircle2 size={11} />
              {rawFiles.length} files
            </span>
          ) : null
        }
      />

      {/* Extension chips */}
      <SectionCard title="📄 Tạo danh sách file (.txt)">
        <div className="d-flex flex-col gap-3">
          <div className="d-flex flex-wrap items-center gap-2">
            {Object.entries(exts).map(([e, v]) => (
              <label key={e} className={`chip ${v ? "is-active" : ""}`}>
                <input type="checkbox" className="sr-only" checked={v} onChange={() => toggleExt(e)} />{e}
              </label>
            ))}
            <div className="d-flex items-center gap-2">
              <span className="label whitespace-nowrap">Khác:</span>
              <input
                className="input input--sm"
                placeholder=".RAF"
                value={customExt}
                onChange={e => setCustomExt(e.target.value)}
              />
            </div>
          </div>
          <p className="form-hint">
            Chọn định dạng → Nhấn <strong>Tạo List</strong> để xuất file .txt danh sách.
            Dùng để đối chiếu hoặc làm nguồn cho chức năng lọc bên dưới.
          </p>
          <button type="button" className="btn btn--primary" onClick={handleBuildList} disabled={!rawFiles}>
            <FileText size={14} />
            Tạo List
          </button>
          {buildListLog && (
            <pre className={`result-note ${buildListLog.startsWith("✅") ? "result-note--success" : "result-note--warning"}`}>
              {buildListLog}
            </pre>
          )}
        </div>
      </SectionCard>

      {/* Smart Sync */}
      <SectionCard title="🔍 Lọc RAW thông minh">
        <div className="d-flex flex-col gap-3">
          <p className="form-hint">
            Tìm và lập danh sách file RAW tương ứng với ảnh đã chọn/duyệt.
            Kết quả xuất ra file .txt để bạn biết file nào cần giữ lại.
          </p>

          {/* Nguồn tham chiếu theo thư mục */}
          <div className="d-flex flex-col gap-3">

            {/* Mode: Thư mục */}
            <div className="bg-secondary border rounded-lg p-3">
              <div className="d-flex flex-col gap-2">
                <div className="text-sm font-bold text-main">📁 Lọc theo thư mục ảnh tham chiếu</div>
                <PathInput
                  placeholder="Thư mục ảnh đã được chọn/duyệt..."
                  value={refFolderName}
                  directory
                  multiple
                  onChange={(name, files) => { setRefFolderName(name); setRefFiles(files ?? null); }}
                  onClear={() => { setRefFolderName(""); setRefFiles(null); }}
                  badge={
                    refFiles ? (
                      <span className="status-pill status-pill--success">
                        <CheckCircle2 size={11} />{refFiles.length} files
                      </span>
                    ) : null
                  }
                />
                <button
                  type="button"
                  className="btn btn--outline btn--sm"
                  disabled={!rawFiles || !refFiles || busy}
                  onClick={handleSyncFolder}
                >
                  {busy && <span className="btn-spinner btn-spinner--dark" />}
                  {busy ? "Đang xử lý..." : "▶ Lọc theo thư mục"}
                </button>
              </div>
            </div>

            {/* Mode: TXT */}
            <div className="bg-secondary border rounded-lg p-3">
              <div className="d-flex flex-col gap-2">
                <div className="text-sm font-bold text-main">📄 Lọc theo file .txt (danh sách tên file)</div>
                <PathInput
                  placeholder="Chọn file .txt danh sách..."
                  accept=".txt"
                  value={txtFile}
                  onChange={(name, files) => { setTxtFile(name); setTxtFileObj(files?.[0] ?? null); }}
                  onClear={() => { setTxtFile(""); setTxtFileObj(null); }}
                />
                <button
                  type="button"
                  className="btn btn--outline btn--sm"
                  disabled={!rawFiles || !txtFileObj || busy}
                  onClick={handleSyncTxt}
                >
                  {busy && <span className="btn-spinner btn-spinner--dark" />}
                  {busy ? "Đang xử lý..." : "▶ Lọc theo TXT"}
                </button>
              </div>
            </div>

            {/* Mode: Auto scan */}
            <div className="bg-secondary border rounded-lg p-3">
              <div className="d-flex flex-col gap-2">
                <div className="text-sm font-bold text-main">📸 Tự động quét (dựa trên thư mục RAW gốc)</div>
                <p className="form-hint">
                  Quét ảnh JPG/PNG đã chọn trong cùng thư mục RAW gốc, tự động tìm RAW tương ứng.
                </p>
                <button
                  type="button"
                  className="btn btn--outline btn--sm"
                  disabled={!rawFiles || busy}
                  onClick={handleSyncAuto}
                >
                  {busy && <span className="btn-spinner btn-spinner--dark" />}
                  {busy ? "Đang xử lý..." : "▶ Tự động quét"}
                </button>
              </div>
            </div>
          </div>
        </div>
      </SectionCard>

      {/* Terminal log */}
      <FilterTerminalBox entries={term} />

      {/* Match result */}
      {matchResult && (
        <div className="d-flex flex-col gap-2">

          {/* Summary */}
          <div className="summary-panel">
            <div className="summary-stat">
              <span className="summary-stat__label">Tổng RAW</span>
              <span className="summary-stat__value">{matchResult.totalRaw}</span>
            </div>
            <div className="summary-stat">
              <span className="summary-stat__label">Khớp</span>
              <span className="summary-stat__value summary-stat__value--success">{matchResult.matched.length}</span>
            </div>
            <div className="summary-stat">
              <span className="summary-stat__label">Lỗi/Trùng</span>
              <span className={`summary-stat__value ${matchResult.errors.length > 0 ? "summary-stat__value--danger" : "summary-stat__value--muted"}`}>
                {matchResult.errors.length}
              </span>
            </div>
          </div>

          {/* Download buttons */}
          <div className="d-flex items-center gap-3">
            <button type="button" className="btn btn--primary" onClick={handleExportMatched} disabled={matchResult.matched.length === 0}>
              <Download size={14} />
              Tải danh sách RAW khớp ({matchResult.matched.length} files)
            </button>
            {matchResult.errors.length > 0 && (
              <button type="button" className="btn btn--danger" onClick={handleExportReport}>
                <AlertTriangle size={14} />
                Báo cáo lỗi ({matchResult.errors.length})
              </button>
            )}
          </div>

          {/* Preview danh sách */}
          {matchResult.matched.length > 0 && (
            <div className="console-box">
              {matchResult.matched.slice(0, 50).map((f, i) => (
                <div key={i} className="console-box__line console-box__line--success">{f}</div>
              ))}
              {matchResult.matched.length > 50 && (
                <div className="console-box__line console-box__line--muted mt-1">
                  ... và {matchResult.matched.length - 50} file khác (xem trong file .txt)
                </div>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
}


/* ─── Tab: LR → C1 ──────────────────────────────────────────── */
function TabLrC1() {
  const { user } = useAuth();
  const [file, setFile] = useState("");
  const [fileObj, setFileObj] = useState<File | null>(null);
  const [status, setStatus] = useState<"idle" | "loading" | "done" | "error">("idle");
  const [msg, setMsg] = useState("");
  const [costFlash, setCostFlash] = useState<string | null>(null);

  const handleConvert = async () => {
    if (!file || !fileObj) return;
    if (!user) { 
      setStatus("error"); 
      setMsg("Đăng nhập để sử dụng tính năng này."); 
      return; 
    }
    
    setStatus("loading"); 
    setMsg("Đang gửi lên server...");

    const fd = new FormData();
    fd.append("file_upload", fileObj);
    fd.append("filename", fileObj.name);

    const res = await apiRequest<{ 
      costyle_content: string;
      gold_deducted?: number;
      coin_deducted?: number;
      new_gold?: number;
    }>("lr_xmp_to_c1.php", fd);
    
    if (res.ok) {
      const data = res.data;

      // ─── THÊM LOGIC FLASH TRỪ TIỀN TẠI ĐÂY ───
      if ((data.gold_deducted || 0) + (data.coin_deducted || 0) > 0) {
        const parts: string[] = [];
        if (data.gold_deducted) parts.push(`-${data.gold_deducted} gold`);
        if (data.coin_deducted) parts.push(`-${data.coin_deducted} xu`);
        setCostFlash(parts.join(" / "));
        setTimeout(() => setCostFlash(null), 1800);
      }
      // ────────────────────────────────────────

      const blob = new Blob([data.costyle_content], { type: "application/xml" });
      const outName = fileObj.name.replace(/\.(xmp|lrtemplate)$/i, "") + ".costyle";
      saveAs(blob, outName);
      setStatus("done"); 
      setMsg("Chuyển đổi thành công! File .costyle đã được tải về.");
    } else {
      setStatus("error"); 
      setMsg("❌ Lỗi: " + res.message);
    }
  };

  const statusTextClass =
    status === "error"   ? "text-danger" :
    status === "done"    ? "text-success" :
    status === "loading" ? "text-info" : "text-secondary";

  return (
    <div className="d-flex flex-col gap-5">
      <div className="tool-hero">
        <div className="tool-hero__badge"><RefreshCw size={28} /></div>
        <div>
          <h2 className="card__title">Lightroom Preset → Capture One Style</h2>
          <p className="card__subtitle">Tự động nhận diện và chuyển đổi file XMP &amp; LRTemplate sang định dạng .costyle.</p>
        </div>
      </div>

      <div className="d-flex flex-col gap-4">
        <PathInput 
          label="File Lightroom (.xmp / .lrtemplate)" 
          placeholder="Kéo thả preset Lightroom, Camera RAW"
          accept=".xmp,.lrtemplate" 
          value={file}
          onChange={(name, files) => { setFile(name); setFileObj(files?.[0] ?? null); setStatus("idle"); setMsg(""); }}
          onClear={() => { setFile(""); setFileObj(null); setStatus("idle"); setMsg(""); }}
          hint="Hỗ trợ: *.xmp · *.lrtemplate" 
          badge={
            file ? (
              <span className="status-pill status-pill--success">
                <CheckCircle2 size={11} />
                OK
              </span>
            ) : null
          }
        />

        {msg && <p className={`text-sm font-medium ${statusTextClass}`}>{msg}</p>}

        <div className="d-flex flex-col items-center gap-2">

          {/* Bọc button và costFlash vào 1 dòng */}
          <div className="d-flex items-center justify-center gap-3">
            <button
              className="btn btn--primary"
              type="button"
              onClick={handleConvert}
              disabled={!file || status === "loading"}
            >
              {status === "loading" && <span className="btn-spinner" />}
              {status === "loading" ? "Đang xử lý..." : "Chuyển Đổi"}
            </button>
            {costFlash && <span className="status-pill status-pill--warning animate-fade-in">{costFlash}</span>}
          </div>

          <p className="form-hint">
            Lưu ý chuyển đổi <strong>không thể đạt 100%</strong> do không gian màu khác nhau.
          </p>
        </div>
      </div>
    </div>
  );
}


/* ─── Tab: Dọn Dẹp ──────────────────────────────────────────── */
/* ─── Clean tab — extension sets (mirrors PeaMark_v66.py) ───── */
const CLEAN_SIDECAR_EXTS = new Set([".xml", ".xmp", ".edl", ".thm", ".acr"]);
const CLEAN_RAW_EXTS     = new Set([".cr2", ".nef", ".arw", ".orf", ".dng", ".raf", ".cr3", ".rw2"]);
const CLEAN_JPG_EXTS     = new Set([".jpg", ".jpeg", ".avif", ".webp"]);
const CLEAN_PNG_EXTS     = new Set([".png", ".tiff", ".tif", ".psd"]);
const CLEAN_VIDEO_EXTS   = new Set([".mp4", ".mkv", ".avi", ".mov", ".wmv", ".flv", ".mpeg", ".mpg", ".mxf"]);
const CLEAN_DUP_VALID    = new Set([...CLEAN_RAW_EXTS, ...CLEAN_JPG_EXTS, ...CLEAN_PNG_EXTS]);
const CLEAN_MEDIA_EXTS   = new Set([...CLEAN_RAW_EXTS, ...CLEAN_VIDEO_EXTS, ...CLEAN_JPG_EXTS, ...CLEAN_PNG_EXTS]);
const DUP_SUFFIX_RE      = /([_\-]\d+|\(\d+\)|\scopy)$/i;

interface CleanFile {
  name: string;
  size: number;
  /** path relative to picked root, e.g. "2024/IMG_0001.xmp" */
  relPath: string;
  /** đường dẫn ĐẦY ĐỦ trên máy — thay cho parentHandle, dùng khi xoá/đổi tên */
  path: string;
  /** for DUPLICATE: new clean name for the kept file (no suffix), or "" */
  renamedKeptName?: string;
  /** for DUPLICATE: đường dẫn đầy đủ của file được GIỮ LẠI (để đổi tên) */
  keptPath?: string;
}

/**
 * Quét 1 thư mục (kể cả toàn bộ thư mục con) và tìm CleanFile theo mode đã
 * chọn — bản THAY THẾ scanCleanDir() cũ. Khác với bản cũ (tự đệ quy qua
 * FileSystemDirectoryHandle, gọi lại chính nó cho mỗi thư mục con), ở đây
 * gọi fsAdapter.scanDirectory() MỘT LẦN DUY NHẤT (đệ quy đã chạy sẵn bên
 * Rust), rồi nhóm kết quả theo TỪNG thư mục cha để áp dụng lại ĐÚNG logic
 * phát hiện SIDECAR/NON_RAW/DUPLICATE như bản cũ cho từng nhóm — 3 nhánh
 * mode bên dưới GIỮ NGUYÊN không đổi so với bản cũ, chỉ đổi nguồn dữ liệu.
 */
async function scanCleanDir(
  rootPath: string,
  mode: CleanMode,
  keepExts: Record<string, boolean>,
  keepNewest: boolean,
): Promise<CleanFile[]> {
  const all = await scanDirectory(rootPath);
  const norm = (p: string) => p.replace(/\\/g, "/");
  const rootNorm = norm(rootPath).replace(/\/$/, "");
  const parentOf = (p: string) => {
    const n = norm(p);
    const idx = n.lastIndexOf("/");
    return idx === -1 ? "" : n.slice(0, idx);
  };

  // Nhóm mọi FILE (bỏ qua thư mục) theo đúng thư mục cha trực tiếp — mỗi
  // nhóm tương đương đúng 1 lần gọi scanCleanDir() đệ quy ở bản cũ.
  const byDir = new Map<string, { name: string; path: string; size: number; mtime: number }[]>();
  for (const f of all) {
    if (f.isDir) continue;
    const dir = parentOf(f.path);
    if (!byDir.has(dir)) byDir.set(dir, []);
    byDir.get(dir)!.push({ name: f.name, path: f.path, size: f.size, mtime: f.mtime });
  }

  const results: CleanFile[] = [];

  for (const [dir, fileEntries] of byDir) {
    const relPrefix = dir.length > rootNorm.length && dir.startsWith(rootNorm) ? dir.slice(rootNorm.length + 1) + "/" : "";

    if (mode === "SIDECAR") {
      const mediaFull  = new Set<string>();
      const mediaStems = new Set<string>();
      for (const { name } of fileEntries) {
        const lo  = name.toLowerCase();
        const ext = lo.includes(".") ? "." + lo.split(".").pop()! : "";
        if (CLEAN_MEDIA_EXTS.has(ext)) {
          mediaFull.add(lo);
          mediaStems.add(lo.replace(/\.[^.]+$/, ""));
        }
      }
      for (const e of fileEntries) {
        const lo   = e.name.toLowerCase();
        const ext  = lo.includes(".") ? "." + lo.split(".").pop()! : "";
        const stem = lo.replace(/\.[^.]+$/, "");
        if (!CLEAN_SIDECAR_EXTS.has(ext)) continue;
        if (!mediaFull.has(stem) && !mediaStems.has(stem)) {
          const stripped = stem.replace(/[ms]\d+$/, "");
          if (!mediaStems.has(stripped)) {
            results.push({ name: e.name, size: e.size, relPath: relPrefix + e.name, path: e.path });
          }
        }
      }
    } else if (mode === "NON_RAW") {
      const keepSet = new Set<string>();
      if (keepExts["DNG"])  keepSet.add(".dng");
      if (keepExts["JPG"])  (keepSet.add(".jpg"), keepSet.add(".jpeg"));
      if (keepExts["PNG"])  keepSet.add(".png");
      if (keepExts["PSD"])  keepSet.add(".psd");
      if (keepExts["TIFF"]) (keepSet.add(".tiff"), keepSet.add(".tif"));
      if (keepExts["WEBP"]) keepSet.add(".webp");

      const standardRaws = new Set([...CLEAN_RAW_EXTS].filter(e => e !== ".dng"));
      const targetExts   = new Set([...CLEAN_JPG_EXTS, ...CLEAN_PNG_EXTS, ".dng", ".webp", ".tiff", ".tif", ".psd"]);
      const baseFiles    = new Set(fileEntries.map(e => e.name.toLowerCase()));

      for (const e of fileEntries) {
        const lo   = e.name.toLowerCase();
        const ext  = lo.includes(".") ? "." + lo.split(".").pop()! : "";
        const stem = lo.replace(/\.[^.]+$/, "");
        if (!targetExts.has(ext) || keepSet.has(ext)) continue;
        let hasOriginal = false;
        for (const rawExt of [...standardRaws, ...CLEAN_VIDEO_EXTS]) {
          if (baseFiles.has(stem + rawExt)) { hasOriginal = true; break; }
        }
        if (hasOriginal) {
          results.push({ name: e.name, size: e.size, relPath: relPrefix + e.name, path: e.path });
        }
      }
    } else if (mode === "DUPLICATE") {
      const sizeMap = new Map<number, Array<{ name: string; path: string; mtime: number; size: number }>>();
      for (const e of fileEntries) {
        const lo  = e.name.toLowerCase();
        const ext = lo.includes(".") ? "." + lo.split(".").pop()! : "";
        if (!CLEAN_DUP_VALID.has(ext)) continue;
        if (!sizeMap.has(e.size)) sizeMap.set(e.size, []);
        sizeMap.get(e.size)!.push({ name: e.name, path: e.path, mtime: e.mtime, size: e.size });
      }
      for (const [, items] of sizeMap) {
        if (items.length < 2) continue;
        const sorted = keepNewest
          ? [...items].sort((a, b) => b.mtime - a.mtime)
          : [...items].sort((a, b) => {
              const aHasSuffix = DUP_SUFFIX_RE.test(a.name.replace(/\.[^.]+$/, "")) ? 1 : 0;
              const bHasSuffix = DUP_SUFFIX_RE.test(b.name.replace(/\.[^.]+$/, "")) ? 1 : 0;
              if (aHasSuffix !== bHasSuffix) return aHasSuffix - bHasSuffix;
              return a.name.length - b.name.length;
            });
        const kept = sorted[0];
        let renamedKeptName: string | undefined;
        const keptStem = kept.name.replace(/\.[^.]+$/, "");
        const keptExt  = kept.name.slice(keptStem.length);
        if (DUP_SUFFIX_RE.test(keptStem)) {
          renamedKeptName = keptStem.replace(DUP_SUFFIX_RE, "") + keptExt;
        }
        for (const extra of sorted.slice(1)) {
          results.push({
            name: extra.name, size: extra.size,
            relPath: relPrefix + extra.name,
            path: extra.path,
            renamedKeptName,
            keptPath: renamedKeptName ? kept.path : undefined,
          });
        }
      }
    }
  }

  return results;
}

type CleanMode = "SIDECAR" | "NON_RAW" | "DUPLICATE";
function TabClean() {
  const { user } = useAuth();
  // Luôn true trong Tauri — không còn nhánh "trình duyệt không hỗ trợ".
  const hasFSA = true;

  const [dirLabel, setDirLabel]     = useState("");
  const [dirPath, setDirPath]       = useState<string | null>(null);
  const [mode, setMode]             = useState<CleanMode>("SIDECAR");
  const [keepExts, setKeepExts]     = useState<Record<string, boolean>>({
    DNG: false, JPG: true, PNG: false, PSD: false, TIFF: false, WEBP: false,
  });
  const [keepNewest, setKeepNewest]     = useState(true);
  const [removeSuffix, setRemoveSuffix] = useState(true);
  const [busy, setBusy]                 = useState(false);
  const [found, setFound]               = useState<CleanFile[]>([]);
  const [log, setLog]                   = useState("");
  const scanned = found.length > 0 || (log !== "" && !busy);

  const MODES: { id: CleanMode; label: string; desc: string }[] = [
    { id: "SIDECAR",   label: "🗂 Sidecar lẻ",    desc: "Xóa file XMP/XML không còn file gốc" },
    { id: "NON_RAW",   label: "🖼 Ảnh NON-RAW",   desc: "Xóa JPG/PNG nếu đã có RAW tương ứng" },
    { id: "DUPLICATE", label: "♻️ Ảnh trùng",     desc: "Dọn file ảnh trùng lặp, giữ 1 bản" },
  ];

  const pickDir = async () => {
    const path = await pickDirectory();
    if (!path) return; // user cancelled
    const label = path.replace(/\\/g, "/").split("/").filter(Boolean).pop() || path;
    setDirPath(path); setDirLabel(label);
    setFound([]); setLog("");
  };

  const clearDir = () => {
    setDirPath(null); setDirLabel(""); setFound([]); setLog("");
  };

  const handleScan = async () => {
    if (!user)    { setLog("⚠️ Vui lòng đăng nhập để sử dụng tính năng này."); return; }
    if (!dirPath) { setLog("⚠️ Chưa chọn thư mục."); return; }
    setBusy(true); setFound([]); setLog("🔍 Đang quét...");
    try {
      const files = await scanCleanDir(dirPath, mode, keepExts, keepNewest);
      setFound(files);
      if (files.length === 0) {
        setLog("✅ Không tìm thấy file nào cần dọn dẹp.");
      } else {
        const totalMB = (files.reduce((s, f) => s + f.size, 0) / (1024 * 1024)).toFixed(2);
        const lines = [
          `📋 Tìm thấy ${files.length} file — tổng ${totalMB} MB`,
          ...files.map(f => ` • ${f.relPath}  (${(f.size / 1024).toFixed(1)} KB)`),
        ];
        if (mode === "DUPLICATE" && removeSuffix) {
          const renames = files.filter(f => f.renamedKeptName);
          if (renames.length > 0) {
            lines.push("", `🏷 ${renames.length} file được giữ lại sẽ được đổi tên (xóa đuôi thừa):`);
            renames.forEach(f => lines.push(` ✏️ ${f.name.replace(/\.[^.]+$/, "")} → ${f.renamedKeptName}`));
          }
        }
        setLog(lines.join("\n"));
      }
    } catch (err: any) {
      setLog("❌ Lỗi khi quét: " + (err?.message ?? String(err)));
    } finally {
      setBusy(false);
    }
  };

  /** Dời toàn bộ file tìm thấy vào thư mục con "To_Delete" thay vì xoá
   *  thẳng — bản web trước đây phải xoá vĩnh viễn (removeEntry) vì trình
   *  duyệt không di chuyển được file giữa các thư mục (xem ghi chú
   *  webLimits ngay bên dưới); ở desktop dùng fsAdapter.moveFilesToFolder()
   *  để làm đúng hành vi an toàn này — có đường hoàn tác, không mất file
   *  ngay lập tức. */
  const handleDelete = async () => {
    if (!window.confirm(`Sẽ dời ${found.length} file vào thư mục con "To_Delete" (không xoá thẳng — bạn có thể hoàn tác bằng cách dời lại).\n\nXác nhận?`)) return;
    setBusy(true);
    let deleted = 0;
    const errors: string[] = [];
    try {
      const res = await moveFilesToFolder(found.map(f => f.path), "To_Delete");
      deleted = res.succeeded;
      errors.push(...res.errors);
    } catch (e: any) {
      errors.push(e?.message ?? String(e));
    }

    // Rename kept files (DUPLICATE + removeSuffix) — giữ nguyên đúng ý bản
    // cũ, chỉ đổi cách đổi tên: gọi thẳng fsAdapter.renameFile() thay vì
    // đọc byte rồi ghi ra tên mới qua createWritable.
    if (mode === "DUPLICATE" && removeSuffix) {
      const toRename = found.filter(f => f.renamedKeptName && f.keptPath);
      const seen = new Set<string>();
      for (const f of toRename) {
        const key = f.renamedKeptName!;
        if (seen.has(key)) continue; seen.add(key);
        try {
          const dir = f.keptPath!.replace(/\\/g, "/").split("/").slice(0, -1).join("/");
          await renameFile(f.keptPath!, `${dir}/${f.renamedKeptName}`);
        } catch { /* skip rename errors silently */ }
      }
    }
    const lines = [`✅ Đã dời ${deleted}/${found.length} file vào To_Delete.`];
    if (errors.length) lines.push("", "⚠️ Lỗi:", ...errors.map(e => " • " + e));
    setLog(lines.join("\n")); setFound([]); setBusy(false);
  };

  return (
    <div className="d-flex flex-col gap-5">
      {/* Directory picker — uses FSA showDirectoryPicker, not PathInput text field */}
      <div className="form-group">
        <label className="label">Thư mục cần dọn dẹp</label>
        <div className="dropzone">
          <UploadCloud size={14} className="dropzone__icon" />
          <span className={`dropzone__text ${dirLabel ? "" : "text-muted"}`}>
            {dirLabel || 'Nhấn "Chọn" để cấp quyền truy cập thư mục...'}
          </span>
          {dirLabel && (
            <button className="dropzone__clear" type="button" onClick={clearDir} title="Xóa">
              <X size={13} />
            </button>
          )}
          {hasFSA
            ? <button className="btn btn--outline btn--sm" type="button" onClick={pickDir}><FolderOpen size={14} /> Chọn</button>
            : <span className="text-xs text-muted px-2">Trình duyệt không hỗ trợ FSA</span>
          }
        </div>
        {!hasFSA && (
          <p className="form-error">
            ⚠️ Tính năng quét thư mục yêu cầu Chrome / Edge 86+. Vui lòng dùng app desktop PeaMark để có đầy đủ chức năng.
          </p>
        )}
      </div>

      {/* Mode selector */}
      <div className="card-grid">
        {MODES.map(m => (
          <label key={m.id} className={`tile ${mode === m.id ? "is-active" : ""}`}
            onClick={() => { setMode(m.id); setFound([]); setLog(""); }}>
            <input type="radio" name="cleanMode" value={m.id} checked={mode === m.id}
              onChange={() => { setMode(m.id); setFound([]); setLog(""); }} className="sr-only" />
            <div className="tile__body">
              <p className="tile__title">{m.label}</p>
              <p className="tile__subtitle">{m.desc}</p>
            </div>
          </label>
        ))}
      </div>

      {/* Mode-specific options */}
      {mode === "NON_RAW" && (
        <div className="d-flex flex-col gap-2 p-3 bg-secondary rounded-lg">
          <span className="label">Giữ lại định dạng:</span>
          <div className="d-flex flex-wrap gap-2">
            {Object.entries(keepExts).map(([e, v]) => (
              <label key={e} className={`chip ${v ? "is-active" : ""}`}>
                <input type="checkbox" checked={v} onChange={() => setKeepExts(p => ({ ...p, [e]: !p[e] }))} className="sr-only" />{e}
              </label>
            ))}
          </div>
        </div>
      )}
      {mode === "DUPLICATE" && (
        <div className="d-flex flex-col gap-2 p-3 bg-secondary rounded-lg">
          <label className="checkbox-row">
            <input type="checkbox" checked={keepNewest} onChange={e => setKeepNewest(e.target.checked)} className="checkbox" />
            Giữ file được sửa gần nhất
          </label>
          <label className="checkbox-row">
            <input type="checkbox" checked={removeSuffix} onChange={e => setRemoveSuffix(e.target.checked)} className="checkbox" />
            Đổi tên file giữ lại (xóa đuôi thừa: _1, _copy…)
          </label>
        </div>
      )}

      {/* Log output */}
      <LogBox content={log} placeholder="Kết quả quét sẽ hiển thị tại đây..." />

      {/* Action buttons */}
      <div className="d-flex items-center gap-3">
        <button className="btn btn--primary" type="button" onClick={handleScan} disabled={!dirPath || busy}>
          {busy && <span className="btn-spinner" />} 🔍 Quét
        </button>
        <button className="btn btn--danger" type="button" onClick={handleDelete} disabled={!scanned || found.length === 0 || busy}>
          {busy && <span className="btn-spinner" />} 🗑 Dời vào To_Delete
        </button>
      </div>

      {/* ĐÃ ĐỔI: bản web phải xin lỗi vì không di chuyển được file giữa các
          thư mục (webLimits ở trên) — trên desktop khả năng này giờ hoạt
          động thật qua fsAdapter.moveFilesToFolder(), nên đổi từ "xin lỗi"
          sang xác nhận đang dùng. Danh sách webLimits (khai báo phía trên)
          không còn được tham chiếu ở đây nữa. */}
      <div className="d-flex items-start gap-2 p-3 bg-secondary rounded-lg opacity-75 text-sm text-muted">
        <span>📦</span>
        <span>File sẽ được DỜI vào thư mục con "To_Delete" ngay trong thư mục gốc — không xoá thẳng, có thể hoàn tác bằng cách dời file trở lại.</span>
      </div>
    </div>
  );
}



/* ─── Tab: Dung lượng (Optimize) ────────────────────────────── */
/* ─── Extension sets (mirrors PeaMark_v66.py constants) ─────── */
const OPT_VIDEO_EXTS  = new Set([".mp4",".mkv",".avi",".mov",".wmv",".flv",".mpeg",".mpg",".mxf"]);
const OPT_RAW_EXTS    = new Set([".cr2",".nef",".arw",".orf",".dng",".raf",".cr3",".rw2"]);
const OPT_IMG_EXTS    = new Set([".jpg",".jpeg",".avif",".webp",".png",".tiff",".tif",".psd"]);
const OPT_SIDECAR_EXTS = new Set([".xml",".xmp",".edl",".thm",".acr"]);

interface OptItem {
  name: string;
  size: number;      // bytes
  isDir: boolean;
  group: string[];   // main + sidecar names
  path?: string;     // đường dẫn đầy đủ trên máy — thay cho dirHandle, dùng khi copy
}

/** Knapsack (0/1) — port of Python run_optimize knapsack branch */
function runKnapsack(pool: OptItem[], limitBytes: number): OptItem[] {
  const SCALE = 1024 * 1024; // 1 MB
  const capacity = Math.floor(limitBytes / SCALE);
  const items: Array<{ w: number; item: OptItem }> = [];
  for (const it of pool) {
    const w = Math.ceil(it.size / SCALE);
    if (w <= capacity) items.push({ w, item: it });
  }
  // DP table
  const dp = new Int32Array(capacity + 1);
  const sel: OptItem[][] = Array.from({ length: capacity + 1 }, () => []);
  for (const { w, item } of items) {
    for (let c = capacity; c >= w; c--) {
      if (dp[c - w] + w > dp[c]) {
        dp[c] = dp[c - w] + w;
        sel[c] = [...sel[c - w], item];
      }
    }
  }
  const knapsackResult = sel[capacity];
  // Greedy fill remaining space (same as Python)
  const picked = new Set(knapsackResult.map(it => it.name + it.size));
  let total = knapsackResult.reduce((s, it) => s + it.size, 0);
  const remaining = pool
    .filter(it => !picked.has(it.name + it.size))
    .sort((a, b) => b.size - a.size);
  const result = [...knapsackResult];
  for (const it of remaining) {
    if (total + it.size <= limitBytes) { result.push(it); total += it.size; }
  }
  return result;
}

/** Sequential — port of Python run_optimize sequential branch */
function runSequential(pool: OptItem[], limitBytes: number): OptItem[] {
  const result: OptItem[] = [];
  let total = 0;
  for (const item of pool) {
    if (total + item.size <= limitBytes) { result.push(item); total += item.size; }
  }
  return result;
}

/**
 * Đọc 1 thư mục và trả về OptItems — bản THAY TH  cho scanDirHandle() cũ
 * (vốn browse trực tiếp qua FileSystemDirectoryHandle, chỉ chạy được trên
 * Chromium). Ở đây gọi fsAdapter.scanDirectory() — quét đệ quy chạy bên
 * Rust, trả về 1 danh sách PHẲNG toàn bộ file/thư mục con chỉ trong 1 lần
 * gọi. TOÀN BỘ logic lọc theo đuôi file + gộp sidecar bên dưới GIỮ NGUYÊN
 * không đổi so với bản cũ — chỉ đổi cách lấy dữ liệu đầu vào.
 */
async function scanDirHandle(
  rootPath: string,
  opts: { incDir: boolean; incVid: boolean; incRaw: boolean; incImg: boolean }
): Promise<OptItem[]> {
  const all = await scanDirectory(rootPath);

  const norm = (p: string) => p.replace(/\\/g, "/");
  const root = norm(rootPath).replace(/\/$/, "");
  const parentOf = (p: string) => {
    const n = norm(p);
    const idx = n.lastIndexOf("/");
    return idx === -1 ? "" : n.slice(0, idx);
  };

  // Entries trực tiếp trong root — tương đương 1 vòng "entries()" không đệ
  // quy ở bản cũ (đệ quy thật đã xảy ra bên trong scanDirectory/Rust rồi).
  const topLevel = all.filter(f => parentOf(f.path) === root);

  // Tổng dung lượng 1 thư mục con = tổng size mọi FILE có path nằm trong
  // nó — thay cho calcDirSize() đệ quy cũ; giờ chỉ lọc lại trên danh sách
  // đã quét sẵn 1 lần, không cần gọi đệ quy thêm.
  const dirSize = (dirPath: string): number => {
    const prefix = norm(dirPath) + "/";
    return all.filter(f => !f.isDir && norm(f.path).startsWith(prefix)).reduce((s, f) => s + f.size, 0);
  };

  const entries = topLevel.map(e => ({
    name: e.name,
    path: e.path,
    size: e.isDir ? dirSize(e.path) : e.size,
    isDir: e.isDir,
  }));

  // Sort: dirs first then files, Windows-style (case-insensitive) — giữ
  // nguyên y hệt bản cũ.
  entries.sort((a, b) => {
    if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
    return a.name.localeCompare(b.name, undefined, { sensitivity: "base", numeric: true });
  });

  const fileEntries = entries.filter(e => !e.isDir);
  const usedSidecar = new Set<string>();
  const pool: OptItem[] = [];

  for (const e of entries) {
    if (usedSidecar.has(e.name)) continue;
    const ext = e.name.includes(".") ? "." + e.name.split(".").pop()!.toLowerCase() : "";
    let isValid = false;
    if (opts.incDir && e.isDir) isValid = true;
    else if (opts.incVid && OPT_VIDEO_EXTS.has(ext)) isValid = true;
    else if (opts.incRaw && OPT_RAW_EXTS.has(ext)) isValid = true;
    else if (opts.incImg && OPT_IMG_EXTS.has(ext)) isValid = true;

    if (!isValid || e.size === 0) continue;

    // Collect sidecars (same stem, sidecar extension) — giữ nguyên y hệt bản cũ.
    const stem = e.name.toLowerCase().replace(/\.[^.]+$/, "");
    const group: string[] = [e.name];
    if (!e.isDir) {
      for (const fe of fileEntries) {
        if (fe.name === e.name) continue;
        const feExt = "." + fe.name.split(".").pop()!.toLowerCase();
        if (OPT_SIDECAR_EXTS.has(feExt) && fe.name.toLowerCase().startsWith(stem)) {
          group.push(fe.name);
          usedSidecar.add(fe.name);
        }
      }
    }
    pool.push({ name: e.name, size: e.size, isDir: e.isDir, group, path: e.path });
  }
  return pool;
}
// calcDirSize() cũ không còn cần thiết — scanDirectory() (Rust) đã quét đệ
// quy sẵn 1 lần; dirSize() ở trên chỉ lọc lại trên đúng kết quả đó.

function fmtGB(bytes: number): string {
  return (bytes / 1073741824).toFixed(4) + " GB";
}

function TabOptimize() {
  const { user } = useAuth();
  // Each slot: { label (display name), path (đường dẫn thật trên máy) }
  // ĐÃ ĐỔI: trước là { handle: FileSystemDirectoryHandle | null } (FSA) —
  // giờ là path string, lấy từ fsAdapter.pickDirectory() (dialog Tauri).
  type DirSlot = { label: string; path: string | null };
  const [slots, setSlots] = useState<DirSlot[]>([{ label: "", path: null }]);
  const [incDir, setIncDir] = useState(true);
  const [incVid, setIncVid] = useState(false);
  const [incRaw, setIncRaw] = useState(false);
  const [incImg, setIncImg] = useState(false);
  const [minus, setMinus] = useState("0");
  const [limit, setLimit] = useState("14.8");
  const [mode, setMode] = useState<"knapsack" | "sequential">("knapsack");
  const [log, setLog] = useState("");
  const [result, setResult] = useState<OptItem[]>([]);
  const [busy, setBusy] = useState(false);
  const [hasResult, setHasResult] = useState(false);
  const [destDir, setDestDir] = useState<string | null>(null); // MỚI: đích để copy file thật

  // Luôn true trong Tauri — không còn nhánh "trình duyệt không hỗ trợ" như
  // bản web cũ (hasFSA check + fallback webkitdirectory).
  const hasFSA = true;

  const addSlot = () => setSlots(p => [...p, { label: "", path: null }]);
  const removeSlot = (i: number) => setSlots(p => p.filter((_, idx) => idx !== i));

  const pickDir = async (i: number) => {
    const path = await pickDirectory();
    if (!path) return; // user cancelled
    const label = path.replace(/\\/g, "/").split("/").filter(Boolean).pop() || path;
    setSlots(p => p.map((s, idx) => idx === i ? { label, path } : s));
  };

  const handleScan = async () => {
    if (!user) { setLog("⚠️ Vui lòng đăng nhập để sử dụng tính năng này."); return; }
    if (!incDir && !incVid && !incRaw && !incImg) { setLog("⚠️ Hãy chọn ít nhất một loại file để quét (Folder / Video / RAW / Ảnh)."); return; }
    const activeSlots = slots.filter(s => s.path !== null);
    if (activeSlots.length === 0) { setLog("⚠️ Chưa chọn thư mục nào."); return; }

    const actualLimitGB = (parseFloat(limit) || 14.8) - (parseFloat(minus) || 0);
    if (actualLimitGB <= 0) { setLog("⚠️ Giới hạn dung lượng phải lớn hơn 0."); return; }
    const limitBytes = actualLimitGB * 1073741824;

    setBusy(true);
    setLog("⏳ Đang quét thư mục...");
    setHasResult(false);
    setResult([]);

    try {
      let pool: OptItem[] = [];
      for (const slot of activeSlots) {
        setLog(prev => prev + `\n   📂 Đang đọc: ${slot.label}`);
        const items = await scanDirHandle(slot.path!, { incDir, incVid, incRaw, incImg });
        pool = pool.concat(items);
      }

      if (pool.length === 0) {
        setLog("⚠️ Không tìm thấy file nào khớp với bộ lọc đã chọn.");
        setBusy(false);
        return;
      }

      setLog(prev => prev + `\n✅ Tìm thấy ${pool.length} mục. Đang tính toán tổ hợp tối ưu...`);

      // Run algorithm in next tick to let UI update
      await new Promise(r => setTimeout(r, 10));

      const res = mode === "knapsack"
        ? runKnapsack(pool, limitBytes)
        : runSequential(pool, limitBytes);

      const totalBytes = res.reduce((s, it) => s + it.size, 0);

      // Build log output
      const lines: string[] = [
        `\n━━━━ Kết quả (${mode === "knapsack" ? "Tổ hợp tối ưu" : "Lần lượt"}) ━━━━`,
      ];
      for (const it of res) {
        lines.push(` • ${it.name}  (${fmtGB(it.size)})`);
      }
      lines.push(`\nTOTAL: ${fmtGB(totalBytes)}  /  Giới hạn: ${fmtGB(limitBytes)}`);
      lines.push(`Số mục: ${res.length} / ${pool.length}`);

      setLog(prev => prev + "\n" + lines.join("\n"));
      setResult(res);
      setHasResult(res.length > 0);

      logUsage("optimize", {
        limit_gb: limit,
        minus_gb: minus,
        mode,
        total_items_pool: pool.length,
        files_selected: res.length,
      });
    } catch (err: unknown) {
      setLog(prev => prev + `\n❌ Lỗi: ${(err as Error).message}`);
    } finally {
      setBusy(false);
    }
  };

  const handleCopyList = () => {
    if (!result.length) return;
    const text = result.map(it => it.name).join("\n");
    navigator.clipboard.writeText(text).then(() => {
      setLog(prev => prev + "\n📋 Đã sao chép danh sách vào clipboard.");
    });
  };

  // MỚI — bản web chỉ copy được TÊN file vào clipboard vì không ghi tuỳ ý ra
  // ổ đĩa được; ở desktop có thể copy THẲNG các file đã chọn (kể cả sidecar
  // trong mỗi group) sang 1 thư mục đích thật, qua fsAdapter.copyFilesTo().
  const handleCopyFilesToDest = async () => {
    if (!result.length) return;
    if (!destDir) { setLog(prev => prev + "\n⚠️ Hãy chọn thư mục đích trước."); return; }
    setBusy(true);
    try {
      // Ghép lại path đầy đủ cho từng file trong group (main + sidecar) dựa
      // trên path của item cha — sidecar nằm cùng thư mục nên chỉ cần đổi
      // phần tên file ở cuối path.
      const allPaths: string[] = [];
      for (const it of result) {
        if (!it.path) continue;
        const dir = it.path.replace(/\\/g, "/").split("/").slice(0, -1).join("/");
        for (const fname of it.group) allPaths.push(`${dir}/${fname}`);
      }
      const res = await copyFilesTo(allPaths, destDir);
      const lines = [`✅ Đã sao chép ${res.succeeded}/${allPaths.length} file vào ${destDir}`];
      if (res.errors.length) lines.push("", "⚠️ Lỗi:", ...res.errors.map(e => " • " + e));
      setLog(prev => prev + "\n" + lines.join("\n"));
    } catch (err: unknown) {
      setLog(prev => prev + `\n❌ Lỗi khi sao chép: ${(err as Error).message}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="d-flex flex-col gap-5">
      {/* Directory slots */}
      <div className="form-group">
        <label className="label">Thư mục nguồn</label>
        {slots.map((s, i) => (
          <div key={i} className="d-flex items-center gap-2">
            <div className="dropzone flex-1">
              <UploadCloud size={13} className="dropzone__icon" />
              <input
                className="dropzone__text"
                value={s.label}
                placeholder={hasFSA ? "Chọn thư mục..." : "Trình duyệt không hỗ trợ File System Access API"}
                readOnly
              />
              {s.label && (
                <button
                  className="dropzone__clear"
                  title="Xóa"
                  onClick={() => setSlots(p => p.map((sl, idx) => idx === i ? { label: "", path: null } : sl))}
                >
                  <X size={13} />
                </button>
              )}
              <button
                className="btn btn--outline btn--sm"
                onClick={() => pickDir(i)}
                disabled={!hasFSA}
                title={hasFSA ? "Chọn thư mục" : "Trình duyệt không hỗ trợ"}
              >
                <FolderOpen size={13} /> Chọn
              </button>
            </div>
            {i > 0 && (
              <button className="btn-remove-row" onClick={() => removeSlot(i)}>
                <X size={13} />
              </button>
            )}
          </div>
        ))}
        <button className="btn-add-dashed" onClick={addSlot}>
          <Plus size={13} /> Thêm thư mục
        </button>
        {!hasFSA && (
          <p className="form-error">
            ⚠️ Trình duyệt của bạn không hỗ trợ File System Access API (cần Chrome / Edge 86+).
          </p>
        )}
      </div>

      {/* Controls */}
      <div className="d-flex flex-wrap items-center gap-3">
        {/* Mode toggle */}
        <div className="segmented">
          <button
            className={`segmented__btn segmented__btn--sm d-flex items-center justify-center gap-1 ${mode === "knapsack" ? "is-active" : ""}`}
            onClick={() => setMode("knapsack")}
            title="Knapsack: tìm tổ hợp tối ưu nhất (chậm hơn)"
          >
            <Layers size={13} /> Tổ hợp
          </button>
          <button
            className={`segmented__btn segmented__btn--sm d-flex items-center justify-center gap-1 ${mode === "sequential" ? "is-active" : ""}`}
            onClick={() => setMode("sequential")}
            title="Sequential: nhét lần lượt theo thứ tự"
          >
            <AlignJustify size={13} /> Lần lượt
          </button>
        </div>

        <span className="divider-v" />

        {/* File type checkboxes */}
        <div className="d-flex flex-wrap gap-2">
          {(
            [
              { label: "Folder", val: incDir, set: setIncDir },
              { label: "Video",  val: incVid, set: setIncVid },
              { label: "RAW",    val: incRaw, set: setIncRaw },
              { label: "Ảnh",    val: incImg, set: setIncImg },
            ] as const
          ).map(({ label, val, set }) => (
            <label key={label} className={`chip ${val ? "is-active" : ""}`}>
              <input
                type="checkbox"
                className="sr-only"
                checked={val}
                onChange={e => (set as (v: boolean) => void)(e.target.checked)}
              />
              {label}
            </label>
          ))}
        </div>

        <span className="divider-v" />

        {/* Limit row */}
        <div className="d-flex items-center gap-2">
          <span className="label whitespace-nowrap">Đã dùng:</span>
          <input
            className="input input--sm limit-input"
            value={minus}
            onChange={e => setMinus(e.target.value)}
            title="Dung lượng đã chiếm trước (GB) — sẽ bị trừ khỏi giới hạn"
          />
          <span className="label">/</span>
          <input
            className="input input--sm limit-input"
            value={limit}
            onChange={e => setLimit(e.target.value)}
            title="Tổng giới hạn (GB) — ví dụ 14.8 cho USB 16 GB"
          />
          <span className="label">GB</span>
        </div>
      </div>

      {/* Log output */}
      <LogBox content={log} placeholder="Danh sách file được tính toán sẽ hiển thị tại đây..." />

      {/* Action buttons */}
      <div className="d-flex items-center gap-3">
        <button
          className="btn btn--primary"
          onClick={handleScan}
          disabled={!hasFSA || slots.every(s => !s.path) || busy}
        >
          {busy ? <span className="btn-spinner" /> : <ScanLine size={14} />}
          Quét & Tính Toán
        </button>
        <button
          className="btn btn--outline"
          onClick={handleCopyList}
          disabled={!hasResult}
        >
          <Download size={14} />
          Sao chép danh sách
        </button>
      </div>

      {/* MỚI — chỉ có ở bản desktop: chọn thư mục đích rồi copy thẳng các
          file đã chọn (kèm sidecar) sang đó, thay vì chỉ copy tên vào
          clipboard như bản web. */}
      {hasResult && (
        <div className="d-flex items-center gap-2">
          <div className="dropzone flex-1">
            <FolderOpen size={13} className="dropzone__icon" />
            <input className="dropzone__text" value={destDir || ""} placeholder="Chọn thư mục đích để sao chép file..." readOnly />
            <button className="btn btn--outline btn--sm" onClick={async () => setDestDir(await pickDirectory())}>
              <FolderOpen size={13} /> Chọn
            </button>
          </div>
          <button className="btn btn--primary" onClick={handleCopyFilesToDest} disabled={!destDir || busy}>
            {busy ? <span className="btn-spinner" /> : <Package size={14} />}
            Sao chép file vào thư mục
          </button>
        </div>
      )}
    </div>
  );
}


/* ─── Main Page ──────────────────────────────────────────────── */
export default function ToolsPage() {
  const { user } = useAuth();
  const { locale } = useI18n();
  const isVI = (locale || "vi") === "vi";
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const dynamicCosts = useAppCosts();

  // Parse active tab from URL path (flat NLE slugs):
  //   /tools                   → "peacue" (tab đầu tiên, mặc định)
  //   /tools/peacue            → "peacue"
  //   /tools/filter            → "filter"
  //   /tools/lr-c1             → "lr_c1"
  //   /tools/fcp7-to-capcut    → "nle"
  //   /tools/capcut-to-fcp7    → "nle"
  //   /tools/clean             → "clean"
  //   /tools/optimize          → "optimize"
  const NLE_SLUGS: NleSlug[] = ["capcut-to-fcp7", "fcp7-to-capcut"];
  const pathSegments = pathname.replace(/^\/tools\/?/, "").split("/");
  const firstSegment = pathSegments[0] || TABS[0].route;
  const activeTab: TabId =
    (NLE_SLUGS.includes(firstSegment as NleSlug)
      ? "nle"
      : TABS.find(t => t.route === firstSegment)?.id || (TABS[0].id as TabId)) as TabId;

  const handleTabClick = (t: Tab) => {
    if (t.id === "nle") {
      // Giữ nguyên sub-tab đang active nếu đã ở NLE, không thì về mặc định
      const currentSlug = NLE_SLUGS.includes(firstSegment as NleSlug) ? firstSegment : "capcut-to-fcp7";
      navigate(`/tools/${currentSlug}`);
    } else {
      navigate(`/tools/${t.route}`);
    }
  };

  return (
    <>

      <div className="min-h-screen bg-secondary d-flex flex-col">
        <AppHeader variant="app" />

        <div className="tools-container w-full mx-auto flex-1">
          <h1 className="text-2xl d-flex items-center gap-2 mb-1">
            peamark Tools
            <span className="beta-badge text-white">Beta</span>
          </h1>
          <p className="text-md text-secondary mb-5">
            Đã có phiên bản trên PC
          </p>

          {!user && (
            <div className="auth-notice mb-5">
              <AlertTriangle size={15} />
              Một số tính năng yêu cầu đăng nhập. Vui lòng đăng nhập để sử dụng đầy đủ.
            </div>
          )}

          {/* Main tab bar */}
          <div className="d-flex gap-1 border-bot overflow-x-auto scrollbar-none mb-5" role="tablist">
            {TABS.map(t => {
              // Map key của tab với key trong app_config.json
              // t.id của LR->C1 là "lr_c1", khớp với config. NLE cũng dùng t.cost = null nên không bị ảnh hưởng.
              const displayCost = dynamicCosts[t.id] ?? t.cost;

              return (
                <button
                  key={t.id}
                  role="tab"
                  aria-selected={activeTab === t.id}
                  className={`tab-btn ${activeTab === t.id ? "is-active" : ""}`}
                  onClick={() => handleTabClick(t)}
                >
                  {t.icon}
                  {isVI ? t.labelVI : t.labelEN}
                  {displayCost != null && displayCost > 0 && (
                    <span className="status-pill status-pill--gold">
                      {displayCost} gold
                    </span>
                  )}
                </button>
              );
            })}
          </div>

          {/* Tab panels */}
          <div className="card animate-fade-in" role="tabpanel">
            {activeTab === "peacue"  && <TabPeacue />}
            {activeTab === "filter"   && <TabFilter />}
            {activeTab === "lr_c1"   && <TabLrC1 />}
            {activeTab === "nle"     && <TabNle />}
            {activeTab === "clean"   && <TabClean />}
            {activeTab === "optimize"&& <TabOptimize />}
          </div>
        </div>
      </div>
    </>
  );
}
