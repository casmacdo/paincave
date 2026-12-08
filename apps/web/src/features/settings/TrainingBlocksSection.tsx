import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { localTodayIso } from "../../lib/dates";
import {
  createTrainingBlock,
  listTrainingBlocks,
  updateTrainingBlock,
  type TrainingBlock,
} from "./settingsApi";

export interface TrainingBlocksSectionProps {
  initialBlocks?: TrainingBlock[];
  onLoad?: () => Promise<TrainingBlock[]>;
  onCreate?: (payload: Omit<TrainingBlock, "id">) => Promise<TrainingBlock>;
  onUpdate?: (id: string, payload: Omit<TrainingBlock, "id">) => Promise<TrainingBlock>;
}

export function TrainingBlocksSection({
  initialBlocks,
  onLoad,
  onCreate,
  onUpdate,
}: TrainingBlocksSectionProps) {
  const { t } = useTranslation();
  const [blocks, setBlocks] = useState<TrainingBlock[]>(
    initialBlocks ? [...initialBlocks] : [],
  );
  const [name, setName] = useState("");
  const [sport, setSport] = useState("cycling");
  const [goalEvent, setGoalEvent] = useState("");
  const [phase, setPhase] = useState<TrainingBlock["phase"]>("base");
  const [startDate, setStartDate] = useState(localTodayIso());
  const [endDate, setEndDate] = useState("");
  const [hours, setHours] = useState("6");
  const [loading, setLoading] = useState(initialBlocks === undefined);
  const [statusKey, setStatusKey] = useState<string | null>(null);
  const [errorKey, setErrorKey] = useState<string | null>(null);

  const refresh = async (): Promise<void> => {
    setLoading(true);
    setErrorKey(null);
    try {
      setBlocks(await (onLoad ?? listTrainingBlocks)());
    } catch {
      setErrorKey("settings.blocks.load_failed");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (initialBlocks !== undefined) return;
    void refresh();
  }, [initialBlocks, onLoad]);

  const add = async (): Promise<void> => {
    setErrorKey(null);
    try {
      const created = await (onCreate ?? createTrainingBlock)({
        name,
        sport,
        goal_event: goalEvent.trim() || null,
        target_date: null,
        phase,
        start_date: startDate,
        end_date: endDate || null,
        weekly_hours_target: Number(hours),
        constraints: {},
        active: true,
      });
      setBlocks((current) => [created, ...current]);
      setName("");
      setGoalEvent("");
      setStatusKey("settings.blocks.saved");
    } catch {
      setErrorKey("settings.blocks.save_failed");
    }
  };

  const toggleActive = async (block: TrainingBlock): Promise<void> => {
    try {
      const updated = await (onUpdate ?? updateTrainingBlock)(block.id, {
        name: block.name,
        sport: block.sport,
        goal_event: block.goal_event,
        target_date: block.target_date,
        phase: block.phase,
        start_date: block.start_date,
        end_date: block.end_date,
        weekly_hours_target: block.weekly_hours_target,
        constraints: block.constraints,
        active: !block.active,
      });
      setBlocks((current) => current.map((item) => item.id === updated.id ? updated : item));
      setStatusKey("settings.blocks.saved");
    } catch {
      setErrorKey("settings.blocks.save_failed");
    }
  };

  return (
    <section className="pc-card">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-base font-semibold text-[var(--pc-text)]">{t("settings.blocks.title")}</h2>
        <button type="button" className="btn-secondary min-h-8 px-3 text-xs" onClick={() => void refresh()}>
          {t("common.refresh")}
        </button>
      </div>
      {statusKey ? <p className="mt-3 text-sm text-[var(--pc-accent)]" role="status">{t(statusKey)}</p> : null}
      {errorKey ? <p className="mt-3 text-sm text-[var(--pc-rust)]" role="alert">{t(errorKey)}</p> : null}
      <div className="mt-4 grid gap-3 sm:grid-cols-2">
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">{t("settings.blocks.name")}</span>
          <input value={name} onChange={(event) => setName(event.target.value)} className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3" />
        </label>
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">{t("settings.blocks.sport")}</span>
          <select value={sport} onChange={(event) => setSport(event.target.value)} className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3">
            <option value="cycling">{t("workouts.sports.cycling")}</option>
            <option value="running">{t("workouts.sports.running")}</option>
            <option value="strength">{t("workouts.sports.strength")}</option>
            <option value="mobility">{t("settings.blocks.mobility")}</option>
          </select>
        </label>
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">{t("settings.blocks.goal_event")}</span>
          <input value={goalEvent} onChange={(event) => setGoalEvent(event.target.value)} className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3" />
        </label>
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">{t("settings.blocks.phase")}</span>
          <select value={phase} onChange={(event) => setPhase(event.target.value as TrainingBlock["phase"])} className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3">
            {(["base", "build", "peak", "taper", "recovery"] as const).map((value) => (
              <option key={value} value={value}>{t(`settings.blocks.phases.${value}`)}</option>
            ))}
          </select>
        </label>
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">{t("settings.blocks.start")}</span>
          <input type="date" value={startDate} onChange={(event) => setStartDate(event.target.value)} className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3" />
        </label>
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">{t("settings.blocks.end")}</span>
          <input type="date" value={endDate} onChange={(event) => setEndDate(event.target.value)} className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3" />
        </label>
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">{t("settings.blocks.hours")}</span>
          <input type="number" min={0.5} max={35} value={hours} onChange={(event) => setHours(event.target.value)} className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3" />
        </label>
        <button type="button" className="btn-primary min-h-10 self-end justify-self-start px-4" onClick={() => void add()}>{t("settings.blocks.add")}</button>
      </div>
      {loading ? (
        <p className="mt-3 text-sm text-[var(--pc-muted)]">{t("common.loading")}</p>
      ) : (
        <div className="mt-4 grid gap-2">
          {blocks.map((block) => (
            <article key={block.id} className="flex items-center justify-between gap-3 rounded-xl border border-[var(--pc-border)] p-3">
              <div>
                <p className="text-sm font-medium">{block.name}</p>
                <p className="text-xs text-[var(--pc-muted)]">
                  {t(`settings.blocks.phases.${block.phase}`)} · {block.start_date}
                  {block.end_date ? ` → ${block.end_date}` : ""} · {block.weekly_hours_target} h/sem
                </p>
                {block.goal_event ? <p className="text-xs text-[var(--pc-muted)]">{t("settings.blocks.goal_event")}: {block.goal_event}</p> : null}
              </div>
              <button type="button" className="btn-secondary min-h-8 px-3 text-xs" onClick={() => void toggleActive(block)}>
                {block.active ? t("settings.blocks.deactivate") : t("settings.blocks.activate")}
              </button>
            </article>
          ))}
        </div>
      )}
    </section>
  );
}
