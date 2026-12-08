import { useTranslation } from "react-i18next";

import { IntegrationsSection } from "./IntegrationsSection";
import { NotesSection } from "./NotesSection";
import { ProfileSection } from "./ProfileSection";
import { ThresholdsSection } from "./ThresholdsSection";
import { TokensSection } from "./TokensSection";
import { TrainingBlocksSection } from "./TrainingBlocksSection";

export function SettingsPage() {
  const { t } = useTranslation();
  return (
    <main className="destination" data-testid="settings-page">
      <header className="destination-header">
        <p className="eyebrow">{t("app.name")}</p>
        <h1>{t("pages.settings.title")}</h1>
        <p>{t("pages.settings.subtitle")}</p>
      </header>
      <div className="grid gap-4">
        <ProfileSection />
        <ThresholdsSection />
        <TrainingBlocksSection />
        <IntegrationsSection />
        <TokensSection />
        <NotesSection />
      </div>
    </main>
  );
}

export default SettingsPage;
