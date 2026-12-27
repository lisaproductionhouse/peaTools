import { LogOut } from "lucide-react";
import { useAuth } from "../context/AuthContext";

/**
 * Bản RÚT GỌN của AppHeader thật (components/layout/AppHeader trong web
 * app lớn) — file đó không nằm trong những gì bạn đã gửi, và bản thật
 * chắc chắn có các mục điều hướng (Dashboard, Album, Website Builder...)
 * chỉ có nghĩa trong ngữ cảnh web app lớn hơn, không hợp với 1 app desktop
 * độc lập chỉ chứa các tool này.
 *
 * SỬA (rà soát giao diện): 2 class flexbox dùng sai tên ở bản trước —
 * `align-items-center`/`justify-content-between` KHÔNG tồn tại trong
 * utilities.css (tên đúng là `items-center`/`justify-between`) — nên trước
 * đó phần tài khoản không được đẩy sang phải, chỉ nằm sát ngay cạnh tiêu
 * đề. Đồng thời thêm padding ngang bằng đúng --spacing-5 (khớp với
 * .tools-container bên dưới) + viền dưới nhẹ, để trông như 1 thanh header
 * thật thay vì chữ trôi nổi sát mép cửa sổ.
 */
interface AppHeaderProps {
  variant?: "app" | string;
}

export default function AppHeader({ variant: _variant }: AppHeaderProps) {
  const { user, logout } = useAuth();

  return (
    <header
      className="d-flex items-center justify-between border-bot"
      style={{ padding: "14px var(--spacing-5)" }}
    >
      <h1 className="page-title" style={{ marginBottom: 0, fontSize: "var(--font-size-2xl)" }}>PeaMark</h1>
      {user && (
        <div className="d-flex items-center gap-3">
          <span className="text-sm text-secondary">
            👤 {user.email} · 🪙 {user.gold} Gold{user.coin > 0 ? ` · ⚪${user.coin} Xu` : ""}
          </span>
          <button className="btn btn--outline btn--sm" onClick={logout}>
            <LogOut size={13} /> Đăng xuất
          </button>
        </div>
      )}
    </header>
  );
}
