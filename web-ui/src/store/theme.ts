import { create } from "zustand";

type Theme = "dark" | "light";
const KEY = "registry.theme";

function apply(theme: Theme) {
  document.documentElement.classList.toggle("dark", theme === "dark");
}

export const useTheme = create<{ theme: Theme; toggle: () => void }>((set, get) => ({
  theme: localStorage.getItem(KEY) === "light" ? "light" : "dark",
  toggle: () => {
    const next: Theme = get().theme === "dark" ? "light" : "dark";
    localStorage.setItem(KEY, next);
    apply(next);
    set({ theme: next });
  },
}));
