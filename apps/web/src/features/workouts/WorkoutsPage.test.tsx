import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { describe, expect, it, vi } from "vitest";

import i18next from "../../lib/i18n";
import { WorkoutsPage } from "./WorkoutsPage";
import type { WorkoutRecord } from "./workoutApi";

const workout: WorkoutRecord = {
  id: "w1",
  sport: "cycling",
  name: "Sweet Spot",
  description: "Test workout",
  category: "sweet_spot",
  duration_s: 3600,
  spec: {
    schema_version: 1,
    sport: "cycling",
    name: "Sweet Spot",
    description: "Test workout",
    category: "sweet_spot",
    steps: [
      {
        type: "steady",
        duration_s: 600,
        target_ftp: 0.88,
        target_watts: null,
        label: "Work",
        cadence_rpm: 90,
        text_cue: null,
      },
    ],
  },
};

describe("WorkoutsPage optimistic mutations", () => {
  it("shows a duplicate optimistically and replaces it on success", async () => {
    let resolveCreate:
      | ((record: WorkoutRecord) => void)
      | undefined;
    const onCreate = vi.fn(
      () =>
        new Promise<WorkoutRecord>((resolve) => {
          resolveCreate = resolve;
        }),
    );
    render(
      <I18nextProvider i18n={i18next}>
        <WorkoutsPage
          initialWorkouts={[workout]}
          onCreate={onCreate}
        />
      </I18nextProvider>,
    );

    fireEvent.click(screen.getByTestId("duplicate-w1"));
    expect(screen.getAllByText(/Sweet Spot/).length).toBeGreaterThan(1);
    resolveCreate?.({
      ...workout,
      id: "w-copy",
      name: "Sweet Spot — copie",
    });
    await waitFor(() => {
      expect(screen.queryByTestId("duplicate-w-copy")).not.toBeNull();
    });
  });

  it("removes an archived workout and restores it on failure", async () => {
    const onArchive = vi.fn(async () => {
      throw new Error("failed");
    });
    render(
      <I18nextProvider i18n={i18next}>
        <WorkoutsPage
          initialWorkouts={[workout]}
          onArchive={onArchive}
        />
      </I18nextProvider>,
    );

    fireEvent.click(screen.getByTestId("archive-w1"));
    expect(screen.queryByTestId("workout-card-w1")).toBeNull();
    await waitFor(() => {
      expect(screen.getByTestId("workout-card-w1")).toBeInTheDocument();
    });
  });
});
