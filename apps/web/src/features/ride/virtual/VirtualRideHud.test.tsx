import { fireEvent, render, screen } from "@testing-library/react";
import { beforeAll, describe, expect, it, vi } from "vitest";

import i18next, { initializeI18n } from "../../../lib/i18n";

import { VirtualRideHud } from "./VirtualRideHud";

const route = {
  name: "Boucle",
  points: [
    { lat_deg: 45.5, lon_deg: -73.6, elevation_m: 100 },
    { lat_deg: 45.501, lon_deg: -73.599, elevation_m: 112 },
  ],
  loop_route: false,
  sim_mode: true,
  trainer_difficulty_pct: 100,
};

describe("VirtualRideHud", () => {
  beforeAll(async () => {
    await initializeI18n();
    await i18next.changeLanguage("fr-CA");
  });

  it("renders localized controls, grade, distance, and elevation", () => {
    const onViewModeChange = vi.fn();
    render(
      <VirtualRideHud
        route={route}
        distanceM={1250}
        speedKph={24}
        gradePct={6.25}
        viewMode="street"
        fallbackReason="coverage_gap"
        onViewModeChange={onViewModeChange}
      />,
    );

    expect(screen.getByTestId("virtual-view-street")).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(screen.getByTestId("virtual-grade-badge"))
      .toHaveAttribute("data-grade-pct", "6.25");
    expect(screen.getByTestId("virtual-ride-hud"))
      .toHaveAttribute("data-distance-m", "1250.00");
    expect(screen.getByTestId("virtual-elevation-profile")).toBeVisible();
    expect(screen.getByTestId("virtual-fallback-notice")).toBeVisible();

    fireEvent.click(screen.getByTestId("virtual-view-3d"));
    expect(onViewModeChange).toHaveBeenCalledWith("3d");

    fireEvent.click(screen.getByTestId("virtual-view-classic"));
    expect(onViewModeChange).toHaveBeenCalledWith("classic");
  });

  it("uses the English labels after switching locale", async () => {
    await i18next.changeLanguage("en");
    render(
      <VirtualRideHud
        route={route}
        viewMode="street"
        onViewModeChange={() => undefined}
      />,
    );

    expect(screen.getByRole("button", { name: "Street View" })).toBeVisible();
    expect(screen.getByRole("button", { name: "3D Map" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Classic" })).toBeVisible();
  });
});
