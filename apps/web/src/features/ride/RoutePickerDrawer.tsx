import { useTranslation } from "react-i18next";

export interface RoutePickerItem {
  id: string;
  name: string;
  distanceKm?: number;
}

export interface RoutePickerDrawerProps {
  open: boolean;
  items: RoutePickerItem[];
  loadedRouteName?: string | null;
  onClose: () => void;
  onSelect: (item: RoutePickerItem) => void;
}

export function RoutePickerDrawer({
  open,
  items,
  loadedRouteName,
  onClose,
  onSelect,
}: RoutePickerDrawerProps) {
  const { t } = useTranslation();
  if (!open) return null;

  return (
    <aside
      role="dialog"
      aria-modal="true"
      aria-label={t("ride.route_picker")}
      className="fixed bottom-0 right-0 top-[64px] z-30 w-full max-w-md border-l border-[var(--pc-border)] bg-[var(--pc-card)] p-4 shadow-xl"
      data-testid="route-picker-drawer"
    >
      <div className="mb-4 flex items-center justify-between">
        <h2 className="text-lg font-semibold">{t("ride.route_picker")}</h2>
        <button
          type="button"
          className="min-h-11 rounded-xl border border-[var(--pc-border)] px-4"
          onClick={onClose}
        >
          {t("common.cancel")}
        </button>
      </div>
      {loadedRouteName ? (
        <p className="mb-3 rounded-xl bg-[var(--pc-inset)] px-3 py-2 text-sm">
          {t("ride.loaded_route")}: {loadedRouteName}
        </p>
      ) : null}
      {items.length === 0 ? (
        <p className="text-sm text-[var(--pc-muted)]">
          {t("ride.no_routes_available")}
        </p>
      ) : (
        <div className="grid gap-2">
          {items.map((item) => (
            <button
              type="button"
              key={item.id}
              className="min-h-16 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-3 text-left"
              onClick={() => onSelect(item)}
            >
              <span className="block font-semibold">{item.name}</span>
              {item.distanceKm !== undefined ? (
                <span className="mt-1 block text-sm text-[var(--pc-muted)]">
                  {item.distanceKm.toFixed(1)} {t("ride.kilometers")}
                </span>
              ) : null}
            </button>
          ))}
        </div>
      )}
    </aside>
  );
}
