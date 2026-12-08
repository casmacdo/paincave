import { act, fireEvent, render, screen } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { afterEach, describe, expect, it, vi } from "vitest";

import i18next from "../lib/i18n";
import { FinishRideModal } from "./FinishRideModal";

afterEach(() => {
  vi.useRealTimers();
});

describe("FinishRideModal", () => {
  it("defaults RPE and Feel to unset", () => {
    render(
      <I18nextProvider i18n={i18next}>
        <FinishRideModal onClose={() => undefined} />
      </I18nextProvider>,
    );

    const pressedButtons = screen
      .getAllByRole("button")
      .filter((button) => button.getAttribute("aria-pressed") === "true");
    expect(pressedButtons).toHaveLength(0);
  });

  it("leaves Saving after a bounded retry timeout", () => {
    vi.useFakeTimers();
    const send = vi.fn(() => true);
    render(
      <I18nextProvider i18n={i18next}>
        <FinishRideModal
          sendCommand={send}
          retryTimeoutMs={8000}
          onClose={() => undefined}
        />
      </I18nextProvider>,
    );

    fireEvent.click(screen.getByRole("button", { name: "Enregistrer" }));
    expect(send).toHaveBeenCalledWith(
      expect.objectContaining({
        type: "stop_and_save",
        rpe: null,
        feel: null,
      }),
    );
    act(() => {
      vi.advanceTimersByTime(8000);
    });
    expect(screen.queryByText("Enregistrement de la séance...")).toBeNull();
    expect(screen.getByRole("button", { name: "Réessayer le téléversement" })).toBeInTheDocument();
  });
});
