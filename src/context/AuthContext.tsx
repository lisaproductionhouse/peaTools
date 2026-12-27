import { createContext, useContext, useState, useEffect, ReactNode } from "react";
import { fetch } from "@tauri-apps/plugin-http";

/**
 * Giao thức đăng nhập thật, lấy từ chính app Python (do_login_inline,
 * check_local_license, _get_api_headers trong PeaMark.py) — vì bạn không
 * gửi source của LoginPage bên web, đây là nguồn đáng tin cậy nhất để biết
 * chính xác server thật muốn nhận gì:
 *
 *  - POST tới app-api/login.php, body dạng x-www-form-urlencoded.
 *  - Đăng nhập lần đầu: { email, password, lang }.
 *  - Tự đăng nhập lại lúc mở app (đã có token cũ): { email, lang } trong
 *    body, KHÔNG gửi password, kèm header Authorization: Bearer <token cũ>.
 *  - Phản hồi: { status: "success"|khác, email, gold, coin, coin_expiry,
 *    auth_token, message }.
 */

const APP_API_BASE = "https://peamark.com/app-api";
const TOKEN_KEY = "app_token"; // ĐÚNG key mà getJwtToken() trong ToolsPage.tsx đã đọc sẵn — không đổi tên này
const EMAIL_KEY = "app_user_email"; // key riêng, chỉ AuthContext dùng để tự đăng nhập lại

export interface AuthUser {
  email: string;
  gold: number;
  coin: number;
  coinExpiry: string;
}

interface LoginApiResponse {
  status?: string;
  email?: string;
  gold?: number | string;
  coin?: number | string;
  coin_expiry?: string;
  auth_token?: string;
  message?: string;
}

interface AuthContextValue {
  user: AuthUser | null;
  /** true trong lúc đang thử tự đăng nhập lại bằng token đã lưu, lúc mở app */
  loading: boolean;
  loginError: string | null;
  login: (email: string, password: string) => Promise<boolean>;
  logout: () => void;
}

const AuthContext = createContext<AuthContextValue>({
  user: null,
  loading: true,
  loginError: null,
  login: async () => false,
  logout: () => {},
});

export function useAuth() {
  return useContext(AuthContext);
}

async function callLogin(payload: Record<string, string>, token?: string): Promise<LoginApiResponse> {
  const body = new URLSearchParams(payload).toString();
  const headers: Record<string, string> = { "Content-Type": "application/x-www-form-urlencoded" };
  if (token) headers["Authorization"] = `Bearer ${token}`;
  const res = await fetch(`${APP_API_BASE}/login.php`, { method: "POST", headers, body });
  return res.json();
}

function toUser(res: LoginApiResponse, fallbackEmail: string): AuthUser {
  return {
    email: res.email ?? fallbackEmail,
    gold: Number(res.gold ?? 0),
    coin: Number(res.coin ?? 0),
    coinExpiry: res.coin_expiry ?? "",
  };
}

export function AuthProvider({ children }: { children: ReactNode }) {
  const [user, setUser] = useState<AuthUser | null>(null);
  const [loading, setLoading] = useState(true);
  const [loginError, setLoginError] = useState<string | null>(null);

  // Tương đương check_local_license() + do_login_inline(is_token=True) bên
  // Python: có sẵn email+token đã lưu thì thử đăng nhập lại ngay lúc mở app,
  // không bắt gõ lại mật khẩu mỗi lần mở.
  useEffect(() => {
    const savedEmail = localStorage.getItem(EMAIL_KEY);
    const savedToken = localStorage.getItem(TOKEN_KEY);
    if (!savedEmail || !savedToken) { setLoading(false); return; }

    callLogin({ email: savedEmail, lang: "vi" }, savedToken)
      .then(res => {
        if (res.status === "success") {
          setUser(toUser(res, savedEmail));
          if (res.auth_token) localStorage.setItem(TOKEN_KEY, res.auth_token);
        } else {
          // Token hết hạn/bị thu hồi — xoá để lần sau hỏi lại, không kẹt vòng lặp lỗi.
          localStorage.removeItem(TOKEN_KEY);
          localStorage.removeItem(EMAIL_KEY);
        }
      })
      .catch(() => {
        // Mất mạng lúc mở app: KHÔNG xoá phiên đã lưu (có thể chỉ do chưa
        // có mạng) — cứ để người dùng vào app, các tool cần đăng nhập sẽ tự
        // báo lỗi riêng khi thật sự gọi API.
      })
      .finally(() => setLoading(false));
  }, []);

  const login = async (email: string, password: string): Promise<boolean> => {
    setLoginError(null);
    try {
      const res = await callLogin({ email, password, lang: "vi" });
      if (res.status === "success") {
        setUser(toUser(res, email));
        localStorage.setItem(TOKEN_KEY, res.auth_token ?? "");
        localStorage.setItem(EMAIL_KEY, res.email ?? email);
        return true;
      }
      setLoginError(res.message || "Thông tin đăng nhập không đúng.");
      return false;
    } catch {
      setLoginError("Không kết nối được tới server — kiểm tra lại mạng.");
      return false;
    }
  };

  const logout = () => {
    setUser(null);
    localStorage.removeItem(TOKEN_KEY);
    localStorage.removeItem(EMAIL_KEY);
  };

  return (
    <AuthContext.Provider value={{ user, loading, loginError, login, logout }}>
      {children}
    </AuthContext.Provider>
  );
}
