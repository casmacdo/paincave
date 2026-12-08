import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { RouteImageryManifest } from "@paincave/contracts";

import { useOptionalSharedBridge } from "../../bridge/BridgeContext";
import i18next from "../../lib/i18n";
import {
  cacheRouteImageryManifest,
  formatCoverageBadge,
  indexRouteImagery,
} from "./imageryIndexer";
import { RoutePreview } from "./RoutePreview";
import {
  deleteRoute,
  duplicateRoute,
  getRouteDetail,
  getRouteImagery,
  importGpxRoute,
  listRoutes,
  setDefaultRoute,
  updateRoute,
  type RouteDetail,
  type RouteRecord,
  type RouteUpdatePayload,
} from "./routesApi";

export interface RoutesPageProps {
  initialRoutes?: RouteRecord[];
  initialDetail?: RouteDetail;
  onLoad?: () => Promise<RouteRecord[]>;
  onLoadDetail?: (id: string) => Promise<RouteDetail>;
  onImport?: (file: File, name?: string) => Promise<RouteDetail>;
  onUpdate?: (id: string, payload: RouteUpdatePayload) => Promise<RouteDetail>;
  onDuplicate?: (id: string, name?: string) => Promise<RouteDetail>;
  onSetDefault?: (id: string) => Promise<{ ok: boolean }>;
  onDelete?: (id: string) => Promise<void>;
}

export function RoutesPage({
  initialRoutes,
  initialDetail,
  onLoad,
  onLoadDetail,
  onImport,
  onUpdate,
  onDuplicate,
  onSetDefault,
  onDelete,
}: RoutesPageProps) {
  const { t } = useTranslation();
  const bridge = useOptionalSharedBridge();
  const locale = i18next.resolvedLanguage?.startsWith("en") ? "en" : "fr-CA";

  const [routes, setRoutes] = useState<RouteRecord[]>(
    initialRoutes ? [...initialRoutes] : [],
  );
  const [detail, setDetail] = useState<RouteDetail | null>(
    initialDetail ?? null,
  );
  const [selectedId, setSelectedId] = useState<string | null>(
    initialDetail?.route.id ??
      initialRoutes?.find((route) => route.is_default)?.id ??
      initialRoutes?.[0]?.id ??
      null,
  );
  const [search, setSearch] = useState("");
  const [editing, setEditing] = useState(false);
  const [editName, setEditName] = useState(initialDetail?.route.name ?? "");
  const [editLoop, setEditLoop] = useState(
    initialDetail?.route.loop_route ?? false,
  );
  const [startIndex, setStartIndex] = useState(0);
  const [endIndex, setEndIndex] = useState(
    initialDetail ? Math.max(0, initialDetail.points.length - 1) : 0,
  );
  const [simMode, setSimMode] = useState(true);
  const [difficultyPct, setDifficultyPct] = useState(100);
  const [imagery, setImagery] = useState<RouteImageryManifest | null>(null);
  const [indexingImagery, setIndexingImagery] = useState(false);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [loading, setLoading] = useState(initialRoutes === undefined);
  const [statusKey, setStatusKey] = useState<string | null>(null);
  const [errorKey, setErrorKey] = useState<string | null>(null);

  const loadDetail = onLoadDetail ?? getRouteDetail;

  useEffect(() => {
    if (detail) {
      const last = Math.max(0, detail.points.length - 1);
      setStartIndex(0);
      setEndIndex(last);
      setEditName(detail.route.name);
      setEditLoop(detail.route.loop_route);
      setEditing(false);
    }
  }, [detail]);

  useEffect(() => {
    if (initialRoutes !== undefined) {
      setLoading(false);
      return;
    }
    let mounted = true;
    setLoading(true);
    void (onLoad ?? listRoutes)()
      .then((items) => {
        if (!mounted) return;
        setRoutes(items);
        const selected = items.find((route) => route.is_default) ?? items[0];
        if (selected) setSelectedId(selected.id);
      })
      .catch(() => {
        if (mounted) setErrorKey("routes.errors.load_failed");
      })
      .finally(() => {
        if (mounted) setLoading(false);
      });
    return () => {
      mounted = false;
    };
  }, [initialRoutes, onLoad]);

  useEffect(() => {
    if (!selectedId) {
      setImagery(null);
      return;
    }
    let mounted = true;
    if (initialDetail?.route.id !== selectedId) {
      setErrorKey(null);
      void loadDetail(selectedId)
        .then((next) => {
          if (mounted) setDetail(next);
        })
        .catch(() => {
          if (mounted) setErrorKey("routes.errors.detail_failed");
        });
    }
    if (initialRoutes === undefined) {
      void getRouteImagery(selectedId)
        .then((manifest) => {
          if (mounted) setImagery(manifest);
        })
        .catch(() => {
          if (mounted) setImagery(null);
        });
    }
    return () => {
      mounted = false;
    };
  }, [initialDetail, initialRoutes, loadDetail, selectedId]);

  const refreshRoutes = async (): Promise<RouteRecord[]> => {
    const items = await (onLoad ?? listRoutes)();
    setRoutes(items);
    return items;
  };

  const saveEdit = async (saveAsCopy: boolean): Promise<void> => {
    if (!detail || detail.points.length < 2) return;
    setSaving(true);
    setErrorKey(null);
    const payload: RouteUpdatePayload = {
      name: editName.trim() || detail.route.name,
      loop_route: editLoop,
      trim_start_idx: startIndex,
      trim_end_idx: endIndex,
      save_as_copy: saveAsCopy || detail.route.is_preset,
    };
    try {
      const next = await (onUpdate ?? updateRoute)(detail.route.id, payload);
      setDetail(next);
      setSelectedId(next.route.id);
      await refreshRoutes();
      setEditing(false);
      setStatusKey("routes.status.trimmed");
    } catch {
      setErrorKey("routes.errors.save_failed");
    } finally {
      setSaving(false);
    }
  };

  const cancelEdit = () => {
    if (!detail) return;
    setStartIndex(0);
    setEndIndex(Math.max(0, detail.points.length - 1));
    setEditName(detail.route.name);
    setEditLoop(detail.route.loop_route);
    setEditing(false);
  };

  const handlePrepareVirtualView = async () => {
    if (!detail || detail.points.length < 2) return;
    setIndexingImagery(true);
    setErrorKey(null);
    try {
      const manifest = await indexRouteImagery(detail.route.id, detail.points, {
        routeId: detail.route.id,
        timeoutMs: 12000,
      });
      await cacheRouteImageryManifest(manifest, detail.route.id);
      setImagery(manifest);
      setStatusKey("routes.status.imagery_indexed");
    } catch {
      setErrorKey("routes.errors.imagery_failed");
    } finally {
      setIndexingImagery(false);
    }
  };

  const importFile = async (file: File): Promise<void> => {
    if (!file.name.toLowerCase().endsWith(".gpx")) {
      setStatusKey(null);
      setErrorKey("routes.errors.unsupported_file");
      return;
    }
    setStatusKey(null);
    setErrorKey(null);
    try {
      const next = await (onImport ?? importGpxRoute)(file);
      const items = await refreshRoutes();
      setRoutes(items);
      setDetail(next);
      setSelectedId(next.route.id);
      setStatusKey("routes.status.imported");
    } catch (error) {
      if (error instanceof Error && error.message.startsWith("routes.")) {
        setErrorKey(error.message);
      } else {
        setErrorKey("routes.errors.import_failed");
      }
    }
  };

  const duplicate = async (route: RouteRecord): Promise<void> => {
    try {
      const next = await (onDuplicate ?? duplicateRoute)(
        route.id,
        `${route.name} — ${t("routes.copy_suffix")}`,
      );
      await refreshRoutes();
      setDetail(next);
      setSelectedId(next.route.id);
      setStatusKey("routes.status.duplicated");
    } catch {
      setErrorKey("routes.errors.operation_failed");
    }
  };

  const setDefault = async (route: RouteRecord): Promise<void> => {
    try {
      await (onSetDefault ?? setDefaultRoute)(route.id);
      await refreshRoutes();
      setStatusKey("routes.status.default_set");
    } catch {
      setErrorKey("routes.errors.operation_failed");
    }
  };

  const remove = async (route: RouteRecord): Promise<void> => {
    try {
      await (onDelete ?? deleteRoute)(route.id);
      setConfirmDeleteId(null);
      const items = await refreshRoutes();
      if (selectedId === route.id) {
        const next = items.find((item) => item.is_default) ?? items[0];
        setSelectedId(next?.id ?? null);
        setDetail(null);
      }
      setStatusKey("routes.status.deleted");
    } catch {
      setErrorKey("routes.errors.operation_failed");
    }
  };

  const maxIndex = detail ? Math.max(0, detail.points.length - 1) : 0;
  const slicedPoints = useMemo(() => {
    if (!detail) return [];
    if (!editing) return detail.points;
    const safeStart = Math.max(0, Math.min(startIndex, maxIndex));
    const safeEnd = Math.max(safeStart, Math.min(endIndex, maxIndex));
    return detail.points.slice(safeStart, safeEnd + 1);
  }, [detail, editing, startIndex, endIndex, maxIndex]);

  const filteredRoutes = useMemo(() => {
    const needle = search.trim().toLowerCase();
    if (!needle) return routes;
    return routes.filter((r) => r.name.toLowerCase().includes(needle));
  }, [routes, search]);

  return (
    <div className="grid gap-4" data-testid="routes-page">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <h2 className="text-lg font-semibold text-[var(--pc-text)]">
            {t("routes.title")}
          </h2>
          <span className="pc-pill">{routes.length}</span>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <input
            type="search"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
            placeholder={t("routes.search_placeholder")}
            className="min-h-9 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 text-sm"
          />
          <label className="btn-primary inline-flex min-h-9 cursor-pointer items-center px-3 text-sm">
            {t("routes.upload")}
            <input
              type="file"
              accept=".gpx,.GPX"
              className="sr-only"
              data-testid="route-gpx-input"
              onChange={(event) => {
                const file = event.target.files?.[0];
                event.target.value = "";
                if (file) void importFile(file);
              }}
            />
          </label>
        </div>
      </div>

      {statusKey ? (
        <p className="text-sm text-[var(--pc-accent)]" role="status">
          {t(statusKey)}
        </p>
      ) : null}
      {errorKey ? (
        <p className="text-sm text-[var(--pc-rust)]" role="alert">
          {t(errorKey)}
        </p>
      ) : null}

      {loading ? (
        <p className="text-sm text-[var(--pc-muted)]">{t("common.loading")}</p>
      ) : (
        <div className="grid gap-4 lg:grid-cols-[300px_minmax(0,1fr)]">
          {/* Route Library List */}
          <aside className="grid content-start gap-2.5">
            {filteredRoutes.length === 0 ? (
              <p className="pc-card text-sm text-[var(--pc-muted)]">
                {t("routes.no_routes")}
              </p>
            ) : (
              filteredRoutes.map((route) => (
                <article
                  key={route.id}
                  className={`rounded-2xl border p-3 transition ${
                    selectedId === route.id
                      ? "border-[var(--pc-accent)] bg-[var(--pc-card)]"
                      : "border-[var(--pc-border)] bg-[var(--pc-card)] hover:border-[var(--pc-border-strong)]"
                  }`}
                  data-testid={`route-card-${route.id}`}
                >
                  <button
                    type="button"
                    className="w-full text-left"
                    onClick={() => setSelectedId(route.id)}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate text-sm font-semibold text-[var(--pc-text)]">
                        {route.name}
                      </span>
                      {route.is_default ? (
                        <span className="pc-pill text-[var(--pc-accent)]">
                          ★ {t("routes.default")}
                        </span>
                      ) : null}
                    </div>
                    <p className="mt-1 text-xs tabular-nums text-[var(--pc-muted)]">
                      {(route.distance_m / 1000).toFixed(1)} {t("routes.km")}
                      {typeof route.total_ascent_m === "number"
                        ? ` · +${Math.round(route.total_ascent_m)} m`
                        : ""}
                      {typeof route.max_grade_pct === "number"
                        ? ` · max ${route.max_grade_pct.toFixed(1)}%`
                        : ""}
                    </p>
                  </button>

                  <div className="mt-2.5 flex flex-wrap gap-1.5">
                    <button
                      type="button"
                      className="btn-secondary min-h-8 px-2 text-xs"
                      onClick={() => void duplicate(route)}
                    >
                      {t("routes.duplicate")}
                    </button>
                    {!route.is_default ? (
                      <button
                        type="button"
                        className="btn-secondary min-h-8 px-2 text-xs"
                        onClick={() => void setDefault(route)}
                      >
                        {t("routes.set_default")}
                      </button>
                    ) : null}
                    {!route.is_preset ? (
                      confirmDeleteId === route.id ? (
                        <>
                          <button
                            type="button"
                            className="btn-danger min-h-8 px-2 text-xs"
                            onClick={() => void remove(route)}
                          >
                            {t("routes.confirm_delete")}
                          </button>
                          <button
                            type="button"
                            className="btn-secondary min-h-8 px-2 text-xs"
                            onClick={() => setConfirmDeleteId(null)}
                          >
                            {t("common.cancel")}
                          </button>
                        </>
                      ) : (
                        <button
                          type="button"
                          className="min-h-8 rounded-lg border border-[var(--pc-rust)]/40 px-2 text-xs text-[var(--pc-rust)] hover:bg-[var(--pc-rust-soft)]"
                          onClick={() => setConfirmDeleteId(route.id)}
                        >
                          {t("routes.delete")}
                        </button>
                      )
                    ) : null}
                  </div>
                </article>
              ))
            )}
          </aside>

          {/* Route Detail & Controls */}
          <section className="grid content-start gap-4">
            {detail ? (
              <>
                <RoutePreview
                  name={detail.route.name}
                  points={slicedPoints}
                  onRangeSelect={
                    editing
                      ? (a, b) => {
                          setStartIndex(Math.min(a, b));
                          setEndIndex(Math.max(a, b));
                        }
                      : undefined
                  }
                />

                {/* Load and Ride + Virtual View Imagery Card */}
                <section className="pc-card grid gap-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div>
                      <h3 className="text-base font-semibold text-[var(--pc-text)]">
                        {detail.route.name}
                      </h3>
                      <p className="text-xs text-[var(--pc-muted)]">
                        {detail.points.length} {t("ride.route_points")}
                        {detail.route.loop_route
                          ? ` · ${t("routes.loop")}`
                          : ""}
                      </p>
                    </div>

                    <div className="flex flex-wrap items-center gap-2">
                      {imagery ? (
                        <span
                          className="pc-pill"
                          data-testid="route-imagery-coverage"
                        >
                          {formatCoverageBadge(imagery, locale)}
                        </span>
                      ) : null}
                      <button
                        type="button"
                        disabled={indexingImagery}
                        onClick={() => void handlePrepareVirtualView()}
                        className="btn-secondary min-h-9 px-3 text-xs"
                        data-testid="prepare-virtual-view"
                      >
                        {indexingImagery
                          ? t("routes.indexing_imagery")
                          : t("routes.prepare_virtual_view")}
                      </button>
                      {!editing ? (
                        <button
                          type="button"
                          onClick={() => setEditing(true)}
                          className="btn-secondary min-h-9 px-3 text-xs"
                          data-testid="route-edit-button"
                        >
                          {t("routes.edit")}
                        </button>
                      ) : null}
                    </div>
                  </div>

                  {/* Load and Ride Bar */}
                  {bridge ? (
                    <div className="flex flex-wrap items-center gap-3 border-t border-[var(--pc-border)] pt-3">
                      <div className="pc-segmented" role="group">
                        <button
                          type="button"
                          className={simMode ? "active" : ""}
                          onClick={() => setSimMode(true)}
                        >
                          SIM
                        </button>
                        <button
                          type="button"
                          className={!simMode ? "active" : ""}
                          onClick={() => setSimMode(false)}
                        >
                          ERG
                        </button>
                      </div>

                      {simMode ? (
                        <label className="flex items-center gap-2 text-xs text-[var(--pc-muted)]">
                          <span>
                            {t("ride.sim_difficulty")}: {difficultyPct}%
                          </span>
                          <input
                            type="range"
                            min={0}
                            max={100}
                            step={5}
                            value={difficultyPct}
                            onChange={(event) =>
                              setDifficultyPct(Number(event.target.value))
                            }
                          />
                        </label>
                      ) : null}

                      <button
                        type="button"
                        className="btn-primary ml-auto min-h-9 px-4 text-sm"
                        onClick={() =>
                          void bridge.launchRouteOnTrainer(detail.route.id, {
                            simMode,
                            difficultyPct,
                          })
                        }
                        data-testid="route-load-and-ride"
                      >
                        {t("routes.load_and_ride")}
                      </button>
                    </div>
                  ) : null}
                </section>

                {/* Explicit Edit & Trim Mode */}
                {editing ? (
                  <section
                    className="pc-card grid gap-3"
                    data-testid="route-edit-panel"
                  >
                    <div className="grid gap-3 md:grid-cols-2">
                      <label className="grid gap-1 text-sm">
                        <span className="text-xs text-[var(--pc-muted)]">
                          {t("routes.name")}
                        </span>
                        <input
                          type="text"
                          value={editName}
                          onChange={(event) => setEditName(event.target.value)}
                          className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 text-sm"
                        />
                      </label>
                      <label className="flex items-center gap-2 self-end pb-2 text-sm">
                        <input
                          type="checkbox"
                          checked={editLoop}
                          onChange={(event) =>
                            setEditLoop(event.target.checked)
                          }
                        />
                        {t("routes.loop")}
                      </label>
                    </div>

                    <div className="grid gap-4 md:grid-cols-2">
                      <label className="grid gap-1.5 text-sm">
                        <span className="text-xs text-[var(--pc-muted)]">
                          {t("routes.trim_start")}: {startIndex}
                        </span>
                        <input
                          type="range"
                          min={0}
                          max={maxIndex}
                          value={startIndex}
                          data-testid="route-trim-start"
                          onChange={(event) => {
                            const value = Number(event.target.value);
                            setStartIndex(Math.min(value, endIndex));
                          }}
                        />
                      </label>
                      <label className="grid gap-1.5 text-sm">
                        <span className="text-xs text-[var(--pc-muted)]">
                          {t("routes.trim_end")}: {endIndex}
                        </span>
                        <input
                          type="range"
                          min={0}
                          max={maxIndex}
                          value={endIndex}
                          data-testid="route-trim-end"
                          onChange={(event) => {
                            const value = Number(event.target.value);
                            setEndIndex(Math.max(value, startIndex));
                          }}
                        />
                      </label>
                    </div>

                    <div className="flex flex-wrap gap-2 border-t border-[var(--pc-border)] pt-3">
                      <button
                        type="button"
                        disabled={saving}
                        onClick={() => void saveEdit(false)}
                        className="btn-primary min-h-9 px-4 text-sm"
                        data-testid="route-edit-save"
                      >
                        {t("routes.save")}
                      </button>
                      <button
                        type="button"
                        disabled={saving}
                        onClick={() => void saveEdit(true)}
                        className="btn-secondary min-h-9 px-4 text-sm"
                        data-testid="route-edit-save-copy"
                      >
                        {t("routes.save_copy")}
                      </button>
                      <button
                        type="button"
                        onClick={cancelEdit}
                        className="btn-secondary min-h-9 px-4 text-sm"
                        data-testid="route-edit-cancel"
                      >
                        {t("common.cancel")}
                      </button>
                    </div>
                  </section>
                ) : null}
              </>
            ) : (
              <p className="pc-card text-sm text-[var(--pc-muted)]">
                {t("routes.select_route")}
              </p>
            )}
          </section>
        </div>
      )}
    </div>
  );
}

export default RoutesPage;
