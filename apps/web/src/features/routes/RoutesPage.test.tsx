import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { I18nextProvider } from "react-i18next";

import i18next from "../../lib/i18n";
import { RoutesPage } from "./RoutesPage";
import type { RouteDetail, RouteRecord } from "./routesApi";

const route: RouteRecord = {
  id: "route-1",
  name: "Test route",
  source: "gpx",
  is_preset: false,
  distance_m: 50_000,
  total_ascent_m: 500,
  max_grade_pct: 8,
  loop_route: true,
  is_default: true,
  point_count: 101,
};

const detail: RouteDetail = {
  route,
  points: Array.from({ length: 101 }, (_, index) => ({
    lat_deg: 45.5 + index * 0.001,
    lon_deg: -73.6 + index * 0.001,
    elevation_m: 100 + index,
  })),
};

describe("RoutesPage", () => {
  it("edits trim locally with explicit save and preserves range input node", () => {
    const onUpdate = vi.fn(async (_id: string, _payload: unknown) => detail);
    render(
      <I18nextProvider i18n={i18next}>
        <RoutesPage
          initialRoutes={[route]}
          initialDetail={detail}
          onLoad={async () => [route]}
          onUpdate={onUpdate}
        />
      </I18nextProvider>,
    );

    fireEvent.click(screen.getByTestId("route-edit-button"));
    const start = screen.getByTestId("route-trim-start");
    const originalNode = start;
    fireEvent.change(start, { target: { value: "20" } });
    fireEvent.pointerUp(start);

    expect(screen.getByTestId("route-trim-start")).toBe(originalNode);
    expect(start).toHaveValue("20");
    expect(onUpdate).not.toHaveBeenCalled();

    fireEvent.click(screen.getByTestId("route-edit-save"));
    expect(onUpdate).toHaveBeenCalledWith(
      "route-1",
      expect.objectContaining({
        trim_start_idx: 20,
        trim_end_idx: 100,
      }),
    );
  });

  it("rejects a non-GPX route import in the route API callback", () => {
    const file = new File(["not gpx"], "route.txt", {
      type: "text/plain",
    });
    const onImport = vi.fn(async () => detail);
    render(
      <RoutesPage
        initialRoutes={[route]}
        initialDetail={detail}
        onImport={onImport}
      />,
    );

    fireEvent.change(screen.getByTestId("route-gpx-input"), {
      target: { files: [file] },
    });
    expect(onImport).not.toHaveBeenCalled();
  });
});
