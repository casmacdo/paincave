import { describe, expect, it } from "vitest";

import i18next from "../../lib/i18n";
import {
  buildQuickTemplate,
  getLocalizedTemplateName,
  QUICK_TEMPLATES,
} from "./quickTemplates";

describe("localized quick templates", () => {
  it("uses localized names and step labels", () => {
    const template = QUICK_TEMPLATES.find((item) => item.id === "sweet_spot");
    expect(template).toBeDefined();
    if (!template) return;

    const frName = getLocalizedTemplateName(template, "fr-CA");
    const enName = getLocalizedTemplateName(template, "en");
    expect(frName).not.toBe(enName);

    const spec = buildQuickTemplate(
      "sweet_spot",
      { name: "Test", minutes: 60, targetPct: 88, intervals: 3 },
      "fr-CA",
    );
    expect(spec.sport).toBe("cycling");
    if (!("steps" in spec)) return;
    const repeat = spec.steps.find((step) => step.type === "repeat");
    expect(repeat?.type).toBe("repeat");
  });

  it("includes cycling, running, and strength templates", () => {
    expect(
      QUICK_TEMPLATES.map((template) => template.sport),
    ).toContain("cycling");
    expect(
      QUICK_TEMPLATES.map((template) => template.sport),
    ).toContain("running");
    expect(
      QUICK_TEMPLATES.map((template) => template.sport),
    ).toContain("strength");
  });

  it("keeps the app i18n instance usable", async () => {
    await i18next.changeLanguage("fr-CA");
    expect(i18next.t("workouts.actions.quick_templates")).toBe(
      "Modèles rapides",
    );
  });
});
