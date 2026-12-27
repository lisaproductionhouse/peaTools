import { MemoryRouter, Routes, Route } from "react-router-dom";
import { AuthProvider, useAuth } from "./context/AuthContext";
import { I18nProvider } from "./context/I18nContext";
import ToolsPage from "./pages/ToolsPage";
import LoginPage from "./pages/LoginPage";

/**
 * Cổng đăng nhập: chưa có user → hiện LoginPage; đang thử tự đăng nhập lại
 * bằng token đã lưu (loading) → hiện màn chờ ngắn; có user → vào thẳng
 * ToolsPage. Đơn giản hoá so với 1 vài tab ở bản web (Peacue dùng được mà
 * không cần đăng nhập) — ở đây chặn cứng cho gọn; có thể nới lỏng lại sau
 * nếu muốn giữ đúng hành vi "xem trước, đăng nhập khi cần" của bản web.
 */
function Gate() {
  const { user, loading } = useAuth();

  if (loading) {
    return (
      <div className="d-flex items-center justify-center" style={{ minHeight: "100vh" }}>
        <span className="btn-spinner" />
      </div>
    );
  }

  if (!user) return <LoginPage />;

  return (
    <MemoryRouter initialEntries={["/tools/optimize"]}>
      <Routes>
        <Route path="/tools/*" element={<ToolsPage />} />
      </Routes>
    </MemoryRouter>
  );
}

export default function App() {
  return (
    <AuthProvider>
      <I18nProvider>
        <Gate />
      </I18nProvider>
    </AuthProvider>
  );
}
