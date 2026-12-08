import { render, screen } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { beforeAll, describe, expect, it } from "vitest";

import i18next from "../../lib/i18n";
import { OverviewPage } from "./OverviewPage";

beforeAll(async () => {
  await i18next.changeLanguage("fr-CA");
});

describe("OverviewPage", () => {
  it("shows only planned sessions in Coming up", () => {
    render(
      <I18nextProvider i18n={i18next}>
        <OverviewPage
          initialComingUp={[
            {
              id: "planned",
              scheduled_date: "2026-12-10",
              status: "planned",
              workout_name: "Sortie seuil",
              workout_sport: "cycling",
            },
            {
              id: "done",
              scheduled_date: "2026-12-09",
              status: "completed",
              workout_name: "Séance terminée",
            },
            {
              id: "skipped",
              scheduled_date: "2026-12-11",
              status: "skipped",
              workout_name: "Séance sautée",
            },
          ]}
          initialFitness={{
            ctl: 55,
            atl: 48,
            tsb: 7,
            ramp_rate_7d: 2.5,
          }}
          initialReadiness={{
            hrv_7d_avg: 62,
            resting_hr_7d_avg: 48,
            sleep_hours_7d_avg: 7.8,
          }}
          initialThresholds={{
            ftp_watts: 280,
            lthr_bpm: 172,
          }}
        />
      </I18nextProvider>,
    );

    expect(screen.getByTestId("coming-up-planned")).toBeInTheDocument();
    expect(screen.queryByTestId("coming-up-done")).toBeNull();
    expect(screen.queryByTestId("coming-up-skipped")).toBeNull();
    expect(screen.getByText("FC seuil")).toBeInTheDocument();
  });

  it("uses the English LTHR label when the locale is English", async () => {
    await i18next.changeLanguage("en");
    render(
      <I18nextProvider i18n={i18next}>
        <OverviewPage
          initialComingUp={[]}
          initialThresholds={{ lthr_bpm: 172 }}
        />
      </I18nextProvider>,
    );

    expect(screen.getByText("LTHR")).toBeInTheDocument();
  });
});
