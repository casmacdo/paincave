import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import {
  deleteRide,
  extractRouteFromRide,
  getAthleteProfile,
  getRideDetail,
  patchRideRecord,
  retryStravaUpload,
} from "../features/analytics/analyticsApi";
import { ActivityDetailPanel } from "../features/analytics/ActivityDetailPanel";
import { resolveUnitSystem } from "../features/analytics/activityFormatting";
import type {
  RideDetailResponse,
  RideRecord,
  UnitSystem,
} from "../features/analytics/analyticsTypes";
import type {
  ActivityDetailModalProps,
  RidePatchPayload,
} from "../features/analytics/activityDetailTypes";
export {
  formatActivityDistance,
  formatActivityElevation,
  formatActivityPace,
  formatActivitySpeed,
  formatActivityWeight,
  isImperialUnits,
  resolveUnitSystem,
} from "../features/analytics/activityFormatting";
export type {
  ActivityDetailModalProps,
  RidePatchPayload,
} from "../features/analytics/activityDetailTypes";

function rideFromDetail(
  detail: RideDetailResponse,
): RideRecord {
  return detail.ride;
}

function normalizeLoadedDetail(
  value: RideDetailResponse | RideRecord,
): RideDetailResponse {
  if (
    Object.prototype.hasOwnProperty.call(value, "ride")
  ) {
    return value as RideDetailResponse;
  }
  return { ride: value as RideRecord };
}

function resolveInitialDetail(
  initialDetail: RideDetailResponse | null | undefined,
  detail: RideDetailResponse | null | undefined,
  initialRide: RideRecord | null | undefined,
  ride: RideRecord | null | undefined,
  activity: RideRecord | null | undefined,
): RideDetailResponse | null {
  if (initialDetail) return initialDetail;
  if (detail) return detail;
  if (initialRide) return { ride: initialRide };
  if (ride) return { ride };
  if (activity) return { ride: activity };
  return null;
}

export function ActivityDetailModal({
  rideUuid,
  ride_uuid,
  selectedRideUuid,
  open,
  isOpen,
  visible,
  units,
  athlete,
  profile,
  initialDetail,
  detail,
  initialRide,
  ride,
  activity,
  onClose,
  onDismiss,
  onChanged,
  onChange,
  onDeleted,
  onDelete,
  onRetryStrava,
  onExtractRoute,
  onPatch,
  onLoadDetail,
  onLoadRide,
  onLoadProfile,
}: ActivityDetailModalProps) {
  const { t } = useTranslation();
  const resolvedUuid =
    rideUuid ?? ride_uuid ?? selectedRideUuid ?? "";
  const resolvedVisibility =
    open ?? isOpen ?? visible ?? true;
  const initialDetailState = resolveInitialDetail(
    initialDetail,
    detail,
    initialRide,
    ride,
    activity,
  );
  const [detailState, setDetailState] =
    useState<RideDetailResponse | null>(initialDetailState);
  const [unitSystem, setUnitSystem] =
    useState<UnitSystem>(
      resolveUnitSystem(
        units ?? athlete?.units ?? profile?.units,
      ),
    );
  const [title, setTitle] = useState(
    detailState?.ride.name ?? "",
  );
  const [notes, setNotes] = useState(
    detailState?.ride.notes ?? "",
  );
  const [rpe, setRpe] = useState<number | null>(
    detailState?.ride.rpe ?? null,
  );
  const [feel, setFeel] = useState<number | null>(
    detailState?.ride.feel ?? null,
  );
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [status, setStatus] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const explicitUnits =
      units ?? athlete?.units ?? profile?.units;
    if (explicitUnits) {
      setUnitSystem(resolveUnitSystem(explicitUnits));
      return;
    }
    let mounted = true;
    const loader = onLoadProfile ?? getAthleteProfile;
    void loader()
      .then((value) => {
        if (mounted) {
          setUnitSystem(
            resolveUnitSystem(value.profile?.units),
          );
        }
      })
      .catch(() => undefined);
    return () => {
      mounted = false;
    };
  }, [athlete, onLoadProfile, profile, units]);

  useEffect(() => {
    const initial = resolveInitialDetail(
      initialDetail,
      detail,
      initialRide,
      ride,
      activity,
    );
    if (initial) {
      const record = rideFromDetail(initial);
      setDetailState(initial);
      setTitle(record.name ?? "");
      setNotes(record.notes ?? "");
      setRpe(record.rpe ?? null);
      setFeel(record.feel ?? null);
      return;
    }
    if (!resolvedUuid) {
      setDetailState(null);
      return;
    }
    let mounted = true;
    setLoading(true);
    setError(null);
    setStatus(null);
    const loader =
      onLoadDetail ??
      onLoadRide ??
      ((uuid: string) => getRideDetail(uuid));
    void loader(resolvedUuid)
      .then((value) => {
        if (!mounted) return;
        const next = normalizeLoadedDetail(value);
        setDetailState(next);
        setTitle(next.ride.name ?? "");
        setNotes(next.ride.notes ?? "");
        setRpe(next.ride.rpe ?? null);
        setFeel(next.ride.feel ?? null);
      })
      .catch(() => {
        if (mounted) setError(t("activity.load_failed"));
      })
      .finally(() => {
        if (mounted) setLoading(false);
      });
    return () => {
      mounted = false;
    };
  }, [
    activity,
    detail,
    initialDetail,
    initialRide,
    onLoadDetail,
    onLoadRide,
    resolvedUuid,
    ride,
  ]);

  useEffect(() => {
    if (!resolvedVisibility) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        (onClose ?? onDismiss)?.();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose, onDismiss, resolvedVisibility]);

  if (!resolvedVisibility) return null;

  const record = detailState?.ride;
  const close = onClose ?? onDismiss;
  const notifyChanged = () => {
    (onChanged ?? onChange)?.(resolvedUuid);
  };

  const save = async (): Promise<void> => {
    if (!resolvedUuid) return;
    setSaving(true);
    setError(null);
    setStatus(null);
    const payload: RidePatchPayload = {
      name: title,
      notes,
      rpe,
      feel,
    };
    try {
      const patch = onPatch ?? patchRideRecord;
      await patch(resolvedUuid, payload);
      setStatus(t("activity.saved"));
      notifyChanged();
    } catch {
      setError(t("activity.save_failed"));
    } finally {
      setSaving(false);
    }
  };

  const remove = async (): Promise<void> => {
    if (!resolvedUuid) return;
    setError(null);
    setStatus(null);
    try {
      if (onDelete) {
        await onDelete(resolvedUuid);
      } else {
        await deleteRide(resolvedUuid);
      }
      onDeleted?.(resolvedUuid);
      notifyChanged();
      close?.();
    } catch {
      setError(t("activity.delete_failed"));
    }
  };

  const retryStrava = async (): Promise<void> => {
    if (!resolvedUuid) return;
    setError(null);
    setStatus(null);
    try {
      if (onRetryStrava) {
        await onRetryStrava(resolvedUuid);
      } else {
        await retryStravaUpload(resolvedUuid);
      }
      setStatus(t("activity.strava_retried"));
    } catch {
      setError(t("activity.strava_failed"));
    }
  };

  const extractRoute = async (): Promise<void> => {
    if (!resolvedUuid) return;
    setError(null);
    setStatus(null);
    try {
      if (onExtractRoute) {
        await onExtractRoute(resolvedUuid);
      } else {
        await extractRouteFromRide(resolvedUuid);
      }
      setStatus(t("activity.route_extracted"));
      notifyChanged();
    } catch {
      setError(t("activity.route_failed"));
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/30 p-4"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) close?.();
      }}
      data-testid="activity-detail-backdrop"
    >
      <section
        role="dialog"
        aria-modal="true"
        aria-label={t("activity.review_title")}
        className="max-h-[90vh] w-[min(900px,calc(100vw-32px))] overflow-y-auto rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-5 shadow-xl"
        data-testid="activity-detail-modal"
      >
        <div className="mb-4 flex items-center justify-between gap-3">
          <div>
            <p className="text-xs font-semibold uppercase tracking-wide text-[var(--pc-green)]">
              {t("activity.review_title")}
            </p>
            {record ? (
              <h2 className="mt-1 text-xl font-semibold">
                {record.name || resolvedUuid}
              </h2>
            ) : null}
          </div>
          <button
            type="button"
            className="rounded-lg border border-[var(--pc-border)] px-3 py-2 text-sm"
            onClick={() => close?.()}
            aria-label={t("common.cancel")}
            data-testid="activity-modal-close"
          >
            ×
          </button>
        </div>
        {loading ? (
          <p className="text-sm text-[var(--pc-muted)]">
            {t("common.loading")}
          </p>
        ) : null}
        {error ? (
          <p
            className="mb-3 text-sm text-[var(--pc-rust)]"
            role="alert"
          >
            {error}
          </p>
        ) : null}
        {status ? (
          <p
            className="mb-3 text-sm text-[var(--pc-green)]"
            role="status"
          >
            {status}
          </p>
        ) : null}
        {record ? (
          <ActivityDetailPanel
            record={record}
            detail={detailState}
            rideUuid={resolvedUuid}
            unitSystem={unitSystem}
            title={title}
            notes={notes}
            rpe={rpe}
            feel={feel}
            saving={saving}
            onTitleChange={setTitle}
            onNotesChange={setNotes}
            onRpeChange={setRpe}
            onFeelChange={setFeel}
            onSave={() => void save()}
            onDelete={() => void remove()}
            onRetryStrava={() => void retryStrava()}
            onExtractRoute={() => void extractRoute()}
          />
        ) : null}
      </section>
    </div>
  );
}
