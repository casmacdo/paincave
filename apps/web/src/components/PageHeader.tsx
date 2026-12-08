import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { SafeLink } from "./SafeLink";

export interface PageHeaderProps {
  title: string;
  subtitle?: string;
  backTo?: string;
  backLabel?: string;
  actions?: ReactNode;
}

export function PageHeader({
  title,
  subtitle,
  backTo = "/overview",
  backLabel,
  actions,
}: PageHeaderProps) {
  const { t } = useTranslation();

  return (
    <header className="pc-page-header">
      <div className="pc-page-header-main">
        {backTo ? (
          <SafeLink
            to={backTo}
            className="pc-page-back"
            data-testid="back-to-overview"
          >
            <span aria-hidden="true">←</span>
            <span>{backLabel ?? t("nav.back_to_overview")}</span>
          </SafeLink>
        ) : null}
        <h1 className="pc-h1">{title}</h1>
        {subtitle ? <p className="pc-subtitle">{subtitle}</p> : null}
      </div>
      {actions ? (
        <div className="pc-page-header-actions">{actions}</div>
      ) : null}
    </header>
  );
}
