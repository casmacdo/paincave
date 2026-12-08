import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { RoutePreview } from "./RoutePreview";
import {
  deleteRoute,
  duplicateRoute,
  getRouteDetail,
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
  const [startIndex, setStartIndex] = useState(0);
  const [endIndex, setEndIndex] = useState(0);
  const [loading, setLoading] = useState(
    initialRoutes === undefined,
  );
  const [statusKey, setStatusKey] = useState<string | null>(null);
  const [errorKey, setErrorKey] = useState<string | null>(null);
  const committedTrimRef = useRef<{ key: string } | null>(null);

  const loadDetail = onLoadDetail ?? getRouteDetail;

  useEffect(() => {
    if (detail) {
      const last = Math.max(0, detail.points.length - 1);
      setStartIndex(0);
      setEndIndex(last);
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
        const selected =
          items.find((route) => route.is_default) ?? items[0];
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
    if (!selectedId) return;
    if (initialDetail?.route.id === selectedId) return;
    let mounted = true;
    setErrorKey(null);
    void loadDetail(selectedId)
      .then((next) => {
        if (mounted) setDetail(next);
      })
      .catch(() => {
        if (mounted) setErrorKey("routes.errors.detail_failed");
      });
    return () => {
      mounted = false;
    };
  }, [initialDetail, loadDetail, selectedId]);

  const refreshRoutes = async (): Promise<RouteRecord[]> => {
    const items = await (onLoad ?? listRoutes)();
    setRoutes(items);
    return items;
  };

  const commitTrim = async (): Promise<void> => {
    if (!detail || detail.points.length < 2) return;
    const key = `${detail.route.id}:${startIndex}:${endIndex}`;
    if (committedTrimRef.current?.key === key) return;
    committedTrimRef.current = { key };
    const payload: RouteUpdatePayload = {
      trim_start_idx: startIndex,
      trim_end_idx: endIndex,
      save_as_copy: detail.route.is_preset,
    };
    try {
      const next = await (onUpdate ?? updateRoute)(
        detail.route.id,
        payload,
      );
      setDetail(next);
      await refreshRoutes();
      setStatusKey("routes.status.trimmed");
      setErrorKey(null);
    } catch {
      committedTrimRef.current = null;
      setErrorKey("routes.errors.save_failed");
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
      if (error instanceof Error) {
        setErrorKey(error.message.startsWith("routes.")
          ? error.message
          : "routes.errors.import_failed");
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

  const maxIndex = detail
    ? Math.max(0, detail.points.length - 1)
    : 0;

  return (
    <main className="destination" data-testid="routes-page">
      <header className="destination-header">
        <p className="eyebrow">{t("app.name")}</p>
        <h1>{t("routes.title")}</h1>
        <p>{t("routes.subtitle")}</p>
      </header>
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <label className="primary-button flex min-h-11 cursor-pointer items-center px-4">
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
      {statusKey ? (
        <p className="mb-3 text-sm text-[var(--pc-green)]" role="status">
          {t(statusKey)}
        </p>
      ) : null}
      {errorKey ? (
        <p className="mb-3 text-sm text-[var(--pc-rust)]" role="alert">
          {t(errorKey)}
        </p>
      ) : null}
      {loading ? (
        <p className="text-sm text-[var(--pc-muted)]">{t("common.loading")}</p>
      ) : (
        <div className="grid gap-4 lg:grid-cols-[280px_minmax(0,1fr)]">
          <aside className="grid content-start gap-2">
            {routes.length === 0 ? (
              <p className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4 text-sm text-[var(--pc-muted)]">
                {t("routes.no_routes")}
              </p>
            ) : routes.map((route) => (
              <article
                key={route.id}
                className={
                  selectedId === route.id
                    ? "rounded-2xl border border-[var(--pc-green)] bg-[var(--pc-card)] p-3"
                    : "rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-3"
                }
                data-testid={`route-card-${route.id}`}
              >
                <button
                  type="button"
                  className="w-full text-left"
                  onClick={() => setSelectedId(route.id)}
                >
                  <span className="block font-semibold">{route.name}</span>
                  <span className="mt-1 block text-xs text-[var(--pc-muted)]">
                    {(route.distance_m / 1000).toFixed(1)} {t("routes.km")}
                    {route.is_default ? ` · ${t("routes.default")}` : ""}
                  </span>
                </button>
                <div className="mt-3 flex flex-wrap gap-2">
                  {!route.is_preset ? (
                    <button
                      type="button"
                      className="min-h-9 rounded-lg border border-[var(--pc-border)] px-2 text-xs"
                      onClick={() => void duplicate(route)}
                    >
                      {t("routes.duplicate")}
                    </button>
                  ) : null}
                  <button
                    type="button"
                    className="min-h-9 rounded-lg border border-[var(--pc-border)] px-2 text-xs"
                    onClick={() => void setDefault(route)}
                  >
                    {t("routes.set_default")}
                  </button>
                  {!route.is_preset ? (
                    <button
                      type="button"
                      className="min-h-9 rounded-lg border border-[var(--pc-rust)] px-2 text-xs text-[var(--pc-rust)]"
                      onClick={() => void remove(route)}
                    >
                      {t("routes.delete")}
                    </button>
                  ) : null}
                </div>
              </article>
            ))}
          </aside>
          <section className="grid content-start gap-4">
            {detail ? (
              <>
                <RoutePreview
                  name={detail.route.name}
                  points={detail.points}
                />
                <section className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4">
                  <div className="grid gap-4 md:grid-cols-2">
                    <label className="grid gap-2 text-sm">
                      <span>{t("routes.trim_start")}: {startIndex}</span>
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
                        onPointerUp={() => void commitTrim()}
                        onKeyUp={() => void commitTrim()}
                        onBlur={() => void commitTrim()}
                      />
                    </label>
                    <label className="grid gap-2 text-sm">
                      <span>{t("routes.trim_end")}: {endIndex}</span>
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
                        onPointerUp={() => void commitTrim()}
                        onKeyUp={() => void commitTrim()}
                        onBlur={() => void commitTrim()}
                      />
                    </label>
                  </div>
                </section>
              </>
            ) : (
              <p className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4 text-sm text-[var(--pc-muted)]">
                {t("routes.select_route")}
              </p>
            )}
          </section>
        </div>
      )}
    </main>
  );
}

export default RoutesPage;
