import { useTranslation } from "react-i18next";

export const SECTIONS = ["transcript", "download", "settings"] as const;
export type Section = (typeof SECTIONS)[number];

interface SidebarProps {
  current: Section;
  onSelect: (section: Section) => void;
  /** Short status next to a section (e.g. progress of a running job). */
  badges?: Partial<Record<Section, string>>;
}

export function Sidebar({ current, onSelect, badges = {} }: SidebarProps) {
  const { t } = useTranslation();

  return (
    <nav
      className="flex w-52 shrink-0 flex-col gap-1 border-r border-neutral-200 bg-white p-3 dark:border-neutral-800 dark:bg-neutral-900"
      aria-label="ytools"
    >
      <div className="mb-4 px-3 pt-2 text-lg font-semibold tracking-tight">{t("app.name")}</div>
      {SECTIONS.map((section) => {
        const active = section === current;
        return (
          <button
            key={section}
            type="button"
            onClick={() => onSelect(section)}
            aria-current={active ? "page" : undefined}
            data-testid={`nav-${section}`}
            className={`flex items-center justify-between rounded-md px-3 py-2 text-left text-sm transition-colors ${
              active
                ? "bg-neutral-900 text-white dark:bg-white dark:text-neutral-900"
                : "text-neutral-700 hover:bg-neutral-100 dark:text-neutral-300 dark:hover:bg-neutral-800"
            }`}
          >
            <span>{t(`nav.${section}`)}</span>
            {badges[section] && (
              <span
                data-testid={`badge-${section}`}
                title={section === "download" ? t("download.running") : t("whisper.running")}
                className="ml-2 rounded-full bg-blue-600 px-1.5 py-0.5 text-[10px] font-medium text-white"
              >
                {badges[section]}
              </span>
            )}
          </button>
        );
      })}
    </nav>
  );
}
