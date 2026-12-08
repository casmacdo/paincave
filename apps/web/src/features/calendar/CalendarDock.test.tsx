import { fireEvent, render, screen } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { beforeAll, describe, expect, it, vi } from "vitest";

import i18next from "../../lib/i18n";
import { CalendarDock } from "./CalendarDock";

beforeAll(async () => {
  await i18next.changeLanguage("en");
});

describe("CalendarDock", () => {
  it("shows Load on Trainer only for cycling workouts", () => {
    const onLoadTrainer = vi.fn();
    render(
      <I18nextProvider i18n={i18next}>
        <CalendarDock
          workouts={[
            {
              id: "cycle",
              name: "Cycling",
              sport: "cycling",
              category: "sweet_spot",
            },
            {
              id: "run",
              name: "Running",
              sport: "running",
              category: "tempo",
            },
          ]}
          onLoadTrainer={onLoadTrainer}
        />
      </I18nextProvider>,
    );

    expect(screen.getAllByText("Load on Trainer")).toHaveLength(1);
    fireEvent.click(screen.getByTestId("load-trainer-cycle"));
    expect(onLoadTrainer).toHaveBeenCalledWith(
      expect.objectContaining({ id: "cycle", sport: "cycling" }),
    );
  });
});
