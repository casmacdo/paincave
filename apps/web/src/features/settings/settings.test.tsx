import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { I18nextProvider } from "react-i18next";

import { RateLimitedError } from "../../lib/api";
import i18next from "../../lib/i18n";
import { ProfileSection } from "./ProfileSection";
import { ThresholdsSection } from "./ThresholdsSection";
import {
  garminRetryDelayMs,
  type AthleteProfile,
  type AthleteThreshold,
} from "./settingsApi";

const profile: AthleteProfile = {
  user_id: "user-1",
  display_name: "Rider",
  timezone: "UTC",
  units: "metric",
  primary_sports: ["cycling"],
};

describe("Settings sections", () => {
  it("isolates profile edits when thresholds refresh", () => {
    const thresholds: AthleteThreshold[] = [];
    const loadThresholds = vi.fn(async () => thresholds);
    render(
      <I18nextProvider i18n={i18next}>
        <>
          <ProfileSection initialProfile={profile} />
          <ThresholdsSection
            initialThresholds={thresholds}
            onLoad={loadThresholds}
          />
        </>
      </I18nextProvider>,
    );

    const profileSection = screen
      .getByRole("heading", { name: "Profil" })
      .closest("section");
    if (!profileSection) throw new Error("profile section missing");
    const profileInput = profileSection.querySelector("input");
    if (!(profileInput instanceof HTMLInputElement)) {
      throw new Error("profile input missing");
    }
    fireEvent.change(profileInput, { target: { value: "Unsaved name" } });

    const thresholdSection = screen
      .getByRole("heading", { name: "Seuils" })
      .closest("section");
    if (!thresholdSection) throw new Error("threshold section missing");
    fireEvent.click(
      within(thresholdSection).getByRole("button", {
        name: "Actualiser",
      }),
    );

    expect(profileInput).toHaveValue("Unsaved name");
    expect(loadThresholds).toHaveBeenCalledTimes(1);
  });

  it("uses Retry-After delay for Garmin 429 responses", () => {
    const error = new RateLimitedError("", {}, 12);
    expect(garminRetryDelayMs(error, 0)).toBe(12_000);
  });
});
