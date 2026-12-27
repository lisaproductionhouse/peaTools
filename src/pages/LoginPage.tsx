import { useState, FormEvent } from "react";
import { Mail, Lock, Eye, EyeOff, LogIn } from "lucide-react";
import { useAuth } from "../context/AuthContext";

/**
 * Không có source LoginPage.tsx thật của web (chỉ có auth.css) nên đây là
 * component MỚI viết lại, nhưng dùng ĐÚNG các class đã có sẵn trong
 * auth.css (.auth-hero, .card.auth-card, .auth-mark, .auth-error, ô mật
 * khẩu .auth-pw-input...) để ra đúng hình hài đã thiết kế sẵn, không tự
 * bịa style mới.
 */
export default function LoginPage() {
  const { login, loginError } = useAuth();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [showPw, setShowPw] = useState(false);
  const [busy, setBusy] = useState(false);

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (!email.trim() || !password) return;
    setBusy(true);
    await login(email.trim(), password);
    setBusy(false);
  };

  return (
    <div className="auth-page auth-hero d-flex items-center justify-center" style={{ minHeight: "100vh", position: "relative" }}>
      <div className="card auth-card" style={{ position: "relative", width: "100%" }}>
        <div className="d-flex flex-col items-center gap-3 mb-6">
          <div className="auth-mark d-flex items-center justify-center">
            <span style={{ color: "#fff", fontWeight: 700, fontSize: 18 }}>P</span>
          </div>
          <div className="text-center">
            <h1 className="page-title" style={{ marginBottom: 4 }}>PeaMark</h1>
            <p className="page-subtitle">Đăng nhập để sử dụng các công cụ</p>
          </div>
        </div>

        {loginError && (
          <div className="auth-error p-3 rounded-lg mb-4 text-sm">{loginError}</div>
        )}

        <form onSubmit={handleSubmit} className="d-flex flex-col gap-4">
          <div className="form-group">
            <label className="label" htmlFor="login-email">Email</label>
            <div className="input-group">
              <Mail size={14} style={{ position: "absolute", left: 10, opacity: 0.5 }} />
              <input
                id="login-email"
                type="email"
                className="input"
                style={{ paddingLeft: 32 }}
                value={email}
                onChange={e => setEmail(e.target.value)}
                autoComplete="username"
                required
              />
            </div>
          </div>

          <div className="form-group">
            <label className="label" htmlFor="login-password">Mật khẩu</label>
            <div className="input-group">
              <Lock size={14} style={{ position: "absolute", left: 10, opacity: 0.5 }} />
              <input
                id="login-password"
                type={showPw ? "text" : "password"}
                className="input auth-pw-input"
                style={{ paddingLeft: 32 }}
                value={password}
                onChange={e => setPassword(e.target.value)}
                autoComplete="current-password"
                required
              />
              <button
                type="button"
                className="btn-icon"
                onClick={() => setShowPw(s => !s)}
                tabIndex={-1}
                aria-label={showPw ? "Ẩn mật khẩu" : "Hiện mật khẩu"}
              >
                {showPw ? <EyeOff size={14} /> : <Eye size={14} />}
              </button>
            </div>
          </div>

          <button type="submit" className="btn btn--primary" disabled={busy || !email.trim() || !password}>
            {busy ? <span className="btn-spinner" /> : <LogIn size={14} />}
            ĐĂNG NHẬP
          </button>
        </form>
      </div>
    </div>
  );
}
