import {
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { beforeAll, describe, expect, it, vi } from "vitest";

import i18next from "../lib/i18n";
import { ActivityDetailModal } from "./ActivityDetailModal";

beforeAll(async () => {
  await i18next.changeLanguage("fr-CA");
});

describe("ActivityDetailModal", () => {
  it("clears RPE and Feel with explicit null values", async () => {
    const onPatch = vi.fn(async () => ({ ok: true }));
    render(
      <I18nextProvider i18n={i18next}>
        <ActivityDetailModal
          rideUuid="ride-1"
          initialRide={{
            ride_uuid: "ride-1",
            name: "Sortie",
            notes: "Notes initiales",
            rpe: 7,
            feel: 4,
          }}
          units="metric"
          onPatch={onPatch}
        />
      </I18nextProvider>,
    );

    fireEvent.click(screen.getByTestId("clear-rpe"));
    fireEvent.click(screen.getByTestId("clear-feel"));
    fireEvent.click(screen.getByTestId("activity-save"));

    await waitFor(() => {
      expect(onPatch).toHaveBeenCalledWith("ride-1", {
        name: "Sortie",
        notes: "Notes initiales",
        rpe: null,
        feel: null,
      });
    });
  });

  it("formats distance, elevation and weight for imperial units", () => {
    render(
      <I18nextProvider i18n={i18next}>
        <ActivityDetailModal
          rideUuid="ride-2"
          initialRide={{
            ride_uuid: "ride-2",
            name: "Imperial",
            distance_m: 1609.344,
            elevation_gain_m: 100,
            weight_kg_snapshot: 1,
          }}
          units="imperial"
        />
      </I18nextProvider>,
    );

    expect(screen.getByText("1.0 mi")).toBeInTheDocument();
    expect(screen.getByText("328 ft")).toBeInTheDocument();
    expect(screen.getByText("2.2 lb")).toBeInTheDocument();
  });
});
