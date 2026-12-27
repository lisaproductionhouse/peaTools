import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Cấu hình chuẩn cho Tauri + Vite — port 1420 cố định vì src-tauri/tauri.conf.json
// (devUrl) đã trỏ tới đúng port này.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  envPrefix: ["VITE_", "TAURI_"],
});
