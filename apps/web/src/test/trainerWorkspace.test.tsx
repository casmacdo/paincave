import { fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { I18nextProvider } from "react-i18next";
import { describe, expect, it } from "vitest";

import { TrainerWorkspace } from "../App";
import i18next from "../lib/i18n";

describe("TrainerWorkspace", () => {
  it("keeps the workspace mounted while pushState tabs change", () => {
    render(
      <I18nextProvider i18n={i18next}>
        <MemoryRouter initialEntries={["/trainer/ride"]}>
          <Routes>
            <Route path="/trainer" element={<TrainerWorkspace />}>
              <Route path="ride" element={null} />
              <Route path="routes" element={null} />
              <Route path="bridge" element={null} />
            </Route>
          </Routes>
        </MemoryRouter>
      </I18nextProvider>,
    );

    expect(screen.getByTestId("trainer-workspace")).toHaveAttribute(
      "data-tab",
      "ride",
    );
    fireEvent.click(screen.getByRole("link", { name: "Parcours" }));
    expect(screen.getByTestId("trainer-workspace")).toHaveAttribute(
      "data-tab",
      "routes",
    );
  });
});
