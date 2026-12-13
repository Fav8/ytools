import { useTranslation } from "react-i18next";
import { PageHeader } from "@/components/PageHeader";

export function DownloadPage() {
  const { t } = useTranslation();
  return (
    <section data-testid="page-download">
      <PageHeader title={t("download.title")} subtitle={t("download.subtitle")} />
    </section>
  );
}
