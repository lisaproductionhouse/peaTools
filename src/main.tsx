import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";

// Đúng thứ tự 4 tầng như ghi chú trong chính các file CSS bạn gửi:
// tokens → typography → utilities → buttons → forms → cards → modals →
// dropdown → badges → toast → auth → tools
import "./styles/tokens.css";
import "./styles/typography.css";
import "./styles/utilities.css";
import "./styles/buttons.css";
import "./styles/forms.css";
import "./styles/cards.css";
import "./styles/modals.css";
import "./styles/dropdown.css";
import "./styles/badges.css";
import "./styles/toast.css";
import "./styles/auth.css";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
