import { useTranslation } from "react-i18next";
import { PageHeader } from "@/components/PageHeader";

export function TranscriptPage() {
  const { t } = useTranslation();
  return (
    <section data-testid="page-transcript">
      <PageHeader title={t("transcript.title")} subtitle={t("transcript.subtitle")} />
    </section>
  );
}
