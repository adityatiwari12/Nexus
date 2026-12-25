import { create } from "zustand";
import { persist } from "zustand/middleware";

export type ThemePreference = "system" | "light" | "dark";
export type Density = "compact" | "standard" | "comfortable";

export const ROW_HEIGHT: Record<Density, number> = { compact: 30, standard: 36, comfortable: 44 };

interface Preferences {
  theme: ThemePreference;
  density: Density;
  sidebarCollapsed: boolean;
  setTheme: (theme: ThemePreference) => void;
  setDensity: (density: Density) => void;
  toggleSidebar: () => void;
}

export const usePreferences = create<Preferences>()(
  persist(
    (set) => ({
      theme: "system",
      density: "standard",
      sidebarCollapsed: false,
      setTheme: (theme) => {
        set({ theme });
      },
      setDensity: (density) => {
        set({ density });
      },
      toggleSidebar: () => {
        set((state) => ({ sidebarCollapsed: !state.sidebarCollapsed }));
      },
    }),
    {
      name: "nexus.preferences",
      version: 1,
      // Stored values are untrusted: ignore anything that is not a known option.
      merge: (stored, current) => {
        const saved = (stored ?? {}) as Partial<Record<keyof Preferences, unknown>>;
        return {
          ...current,
          theme:
            saved.theme === "light" || saved.theme === "dark" ? saved.theme : current.theme,
          density:
            saved.density === "compact" || saved.density === "comfortable"
              ? saved.density
              : current.density,
          sidebarCollapsed: saved.sidebarCollapsed === true,
        };
      },
    },
  ),
);
