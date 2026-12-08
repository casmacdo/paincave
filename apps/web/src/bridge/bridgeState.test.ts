import { describe, expect, it } from "vitest";

import type {
  FlattenedStep,
  RoutePayload,
} from "@paincave/contracts";

import {
  applyBridgeEvent,
  createBridgeInitialState,
  prepareBridgeCommand,
  toPersistedBridgeSession,
} from "./bridgeState";

describe("bridge state machine", () => {
  const step: FlattenedStep = {
    step_index: 0,
    label: "Seuil",
    start_offset_s: 0,
    duration_s: 300,
    mode: "erg",
    watts_start: 200,
    watts_end: 220,
    grade_pct: null,
    resistance_pct: null,
    cadence_rpm: 90,
    text_cue: null,
    is_work_interval: true,
  };

  it("restores and clears workout and route state through bridge events", () => {
    const initial = createBridgeInitialState();
    const loaded = applyBridgeEvent(initial, {
      type: "session_state",
      workout_name: "Seuil",
      steps: [step],
      route: null,
      history: [],
    });

    expect(loaded.persistDirty).toBe(true);
    expect(loaded.state.snapshot.loadedWorkoutName).toBe("Seuil");
    expect(loaded.state.snapshot.loadedSteps).toEqual([step]);

    const prepared = prepareBridgeCommand(
      loaded.state,
      { type: "discard" },
      true,
    );
    expect(prepared.persistDirty).toBe(true);
    expect(prepared.state.snapshot.loadedWorkoutName).toBeNull();
  });

  it("prepares a route load immediately and preserves the live history limit", () => {
    const route: RoutePayload = {
      name: "Boucle",
      points: [
        { lat_deg: 45.1, lon_deg: -73.1, elevation_m: 100 },
        { lat_deg: 45.11, lon_deg: -73.11, elevation_m: 110 },
      ],
      loop_route: true,
      sim_mode: true,
      trainer_difficulty_pct: 100,
    };
    const initial = createBridgeInitialState();
    const prepared = prepareBridgeCommand(
      initial,
      {
        type: "load_route",
        name: "Boucle",
        ftp_watts: 250,
        lthr_bpm: 170,
        hrmax_bpm: 190,
        weight_kg: 75,
        route,
      },
      true,
      1000,
    );

    expect(prepared.persistDirty).toBe(true);
    expect(prepared.state.snapshot.loadedRoute).toEqual(route);
    expect(prepared.state.localLoadAtMs).toBe(1000);

    const persisted = toPersistedBridgeSession(prepared.state.snapshot);
    expect(persisted?.loadedRoute).toEqual(route);
  });
});
