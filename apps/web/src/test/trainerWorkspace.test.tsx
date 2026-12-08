import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { I18nextProvider } from "react-i18next";
import { describe, expect, it } from "vitest";

import { TrainerWorkspace } from "../App";
import i18next from "../lib/i18n";

describe("TrainerWorkspace", () => {
  it("keeps the workspace mounted while pushState tabs change and provides a quiet Back to Overview path", () => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <I18nextProvider i18n={i18next}>
          <MemoryRouter initialEntries={["/trainer/ride"]}>
            <Routes>
              <Route path="/trainer/*" element={<TrainerWorkspace />} />
            </Routes>
          </MemoryRouter>
        </I18nextProvider>
      </QueryClientProvider>,
    );

    expect(screen.getByTestId("trainer-workspace")).toHaveAttribute(
      "data-tab",
      "ride",
    );
    expect(screen.getByTestId("back-to-overview")).toHaveAttribute(
      "href",
      "/overview",
    );
    fireEvent.click(screen.getByRole("link", { name: "Parcours" }));
    expect(screen.getByTestId("trainer-workspace")).toHaveAttribute(
      "data-tab",
      "routes",
    );
    fireEvent.click(screen.getByRole("link", { name: "Pont" }));
    expect(screen.getByTestId("trainer-workspace")).toHaveAttribute(
      "data-tab",
      "bridge",
    );
    expect(screen.getByTestId("trainer-bridge-panel")).toBeInTheDocument();
  });
});
