import {
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { beforeAll, describe, expect, it, vi } from "vitest";

import i18next from "../../lib/i18n";
import { MeasurementsPage } from "./MeasurementsPage";

beforeAll(async () => {
  await i18next.changeLanguage("fr-CA");
});

describe("MeasurementsPage Polar guard", () => {
  it("saves one complete attempt, sends day null, and prevents 1Hz repeats", async () => {
    const onSavePolarHrv = vi.fn(async () => ({ ok: true }));
    const renderPage = (
      elapsedS: number,
    ) => (
      <I18nextProvider i18n={i18next}>
        <MeasurementsPage
          authenticated={false}
          startedAtUtc="2026-12-08T10:00:00.000Z"
          hrvStatus={{
            phase: "complete",
            elapsed_s: elapsedS,
            rr_count: 250,
            rmssd_ms: 52,
            average_hr_bpm: 48,
          }}
          onSavePolarHrv={onSavePolarHrv}
        />
      </I18nextProvider>
    );

    const view = render(renderPage(300));
    await waitFor(() => {
      expect(onSavePolarHrv).toHaveBeenCalledTimes(1);
    });

    expect(onSavePolarHrv).toHaveBeenCalledWith({
      day: null,
      hrv_rmssd_ms: 52,
      average_hr_bpm: 48,
      rr_count: 250,
      duration_s: 300,
    });

    view.rerender(renderPage(301));
    await waitFor(() => {
      expect(onSavePolarHrv).toHaveBeenCalledTimes(1);
    });
  });

  it("disables live-stream start when every stream is unchecked", () => {
    render(
      <I18nextProvider i18n={i18next}>
        <MeasurementsPage authenticated={false} />
      </I18nextProvider>,
    );

    fireEvent.click(screen.getByTestId("stream-heart-rate"));
    fireEvent.click(screen.getByTestId("stream-rr"));
    fireEvent.click(screen.getByTestId("stream-ecg"));

    expect(screen.getByTestId("start-live-streams")).toBeDisabled();
  });
});
