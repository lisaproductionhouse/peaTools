import { createContext, useContext, useState, ReactNode } from "react";

/**
 * Bản RÚT GỌN của I18nContext thật bên web. ToolsPage.tsx chỉ đọc đúng 1
 * giá trị — `locale` — rồi tự tính isVI = (locale === "vi") ngay trong
 * component; không có hàm dịch t() nào được gọi (mỗi nơi cần dịch đã tự
 * có sẵn 2 nhãn labelVI/labelEN và tự chọn theo isVI). Giữ đúng interface
 * tối thiểu đó là đủ để ToolsPage.tsx chạy đúng.
 */

type Locale = "vi" | "en";

interface I18nContextValue {
  locale: Locale;
  setLocale: (l: Locale) => void;
}

const I18nContext = createContext<I18nContextValue>({
  locale: "vi",
  setLocale: () => {},
});

export function useI18n() {
  return useContext(I18nContext);
}

export function I18nProvider({ children }: { children: ReactNode }) {
  const [locale, setLocale] = useState<Locale>("vi");
  return (
    <I18nContext.Provider value={{ locale, setLocale }}>
      {children}
    </I18nContext.Provider>
  );
}
