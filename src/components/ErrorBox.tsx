import { useTranslation } from "react-i18next";
import type { AppError } from "@/lib/api";

export function ErrorBox({ error }: { error: AppError }) {
  const { t } = useTranslation();
  return (
    <div
      role="alert"
      data-testid="error-box"
      data-error-code={error.code}
      className="rounded-lg border border-red-200 bg-red-50 p-4 text-sm text-red-900 dark:border-red-900 dark:bg-red-950 dark:text-red-100"
    >
      <p>{t(`errors.${error.code}`)}</p>
      {error.details && (
        <details className="mt-2">
          <summary className="cursor-pointer text-red-700 dark:text-red-300">{t("errors.details")}</summary>
          <pre className="mt-2 max-h-48 overflow-auto whitespace-pre-wrap text-xs">{error.details}</pre>
        </details>
      )}
    </div>
  );
}
