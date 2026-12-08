import { useEffect } from "react";
import {
  QueryClient,
  QueryClientProvider,
  useQuery,
} from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import {
  BrowserRouter,
  Link,
  Navigate,
  Route,
  Routes,
  useLocation,
  useNavigate,
} from "react-router-dom";

import {
  BridgeProvider,
  useOptionalSharedBridge,
} from "./bridge/BridgeContext";
import { AuthScreen } from "./components/AuthScreen";
import { PageHeader } from "./components/PageHeader";
import { AthleteProvider } from "./context/AthleteContext";
import { AnalyticsPage } from "./features/analytics/AnalyticsPage";
import { CalendarPage } from "./features/calendar/CalendarPage";
import { MeasurementsPage } from "./features/measurements/MeasurementsPage";
import { OverviewPage } from "./features/overview/OverviewPage";
import { RidePage } from "./features/ride/RidePage";
import { TrainerBridgePanel } from "./features/ride/TrainerBridgePanel";
import { RoutesPage } from "./features/routes/RoutesPage";
import { SettingsPage } from "./features/settings/SettingsPage";
import { WorkoutsPage } from "./features/workouts/WorkoutsPage";
import { useAutoUpdate } from "./hooks/useAutoUpdate";
import { apiClient, type AuthState } from "./lib/api";

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: false,
      refetchOnWindowFocus: false,
    },
  },
});

type TrainerTab = "ride" | "routes" | "bridge";

const TRAINER_TABS: readonly TrainerTab[] = ["ride", "routes", "bridge"];

function legacyHashPath(hash: string): string | null {
  const clean = hash.trim().replace(/^#/u, "");
  if (!clean) return null;
  if (clean === "overview") return "/overview";
  if (clean === "workouts") return "/workouts";
  if (clean === "calendar") return "/calendar";
  if (clean === "trends") return "/trends";
  if (clean === "measurements") return "/measurements";
  if (clean === "settings") return "/settings";
  if (clean === "trainer" || clean === "trainer/ride") {
    return "/trainer/ride";
  }
  if (clean === "trainer/routes") return "/trainer/routes";
  if (clean === "trainer/bridge") return "/trainer/bridge";
  return null;
}

export function TrainerWorkspace() {
  const { t } = useTranslation();
  const location = useLocation();
  const bridge = useOptionalSharedBridge();
  const tab: TrainerTab = location.pathname.endsWith("/routes")
    ? "routes"
    : location.pathname.endsWith("/bridge")
      ? "bridge"
      : "ride";

  return (
    <main
      className="pc-main trainer-workspace"
      data-testid="trainer-workspace"
      data-tab={tab}
    >
      <PageHeader
        title={t("trainer.title")}
        subtitle={t("trainer.subtitle")}
        backTo="/overview"
        actions={
          <div className="flex flex-wrap items-center gap-3">
            <span
              className={
                bridge?.connected ? "pc-pill pc-pill-green" : "pc-pill pc-pill-red"
              }
            >
              <span
                className={
                  bridge?.connected
                    ? "pc-dot pc-dot-online"
                    : "pc-dot pc-dot-offline"
                }
                aria-hidden="true"
              />
              {bridge?.connected ? t("ride.connected") : t("ride.disconnected")}
            </span>
            <nav className="pc-segmented" aria-label={t("trainer.title")}>
              {TRAINER_TABS.map((trainerTab) => (
                <Link
                  key={trainerTab}
                  to={`/trainer/${trainerTab}`}
                  className={
                    tab === trainerTab
                      ? "pc-segment-btn active"
                      : "pc-segment-btn"
                  }
                  aria-current={tab === trainerTab ? "page" : undefined}
                >
                  {t(`trainer.${trainerTab}`)}
                </Link>
              ))}
            </nav>
          </div>
        }
      />

      <div className={tab === "ride" ? undefined : "hidden"} aria-hidden={tab !== "ride"}>
        <RidePage authenticated />
      </div>
      {tab === "routes" ? <RoutesPage /> : null}
      {tab === "bridge" ? <TrainerBridgePanel /> : null}
    </main>
  );
}

function CalendarRoute() {
  const navigate = useNavigate();
  const bridge = useOptionalSharedBridge();
  return (
    <CalendarPage
      onLoadTrainer={(workout) => {
        if (bridge && workout?.id) {
          void bridge.launchWorkoutOnTrainer(workout.id, {
            workoutName: workout.name,
          });
          return;
        }
        navigate("/trainer/ride");
      }}
    />
  );
}

function AppRoutes() {
  const location = useLocation();
  const navigate = useNavigate();

  useEffect(() => {
    const path = legacyHashPath(location.hash);
    if (path && location.pathname !== path) {
      navigate(`${path}${location.search}`, { replace: true });
    }
  }, [location.hash, location.pathname, location.search, navigate]);

  return (
    <Routes>
      <Route path="/" element={<Navigate to="/overview" replace />} />
      <Route path="/overview" element={<OverviewPage />} />
      <Route path="/workouts" element={<WorkoutsPage />} />
      <Route path="/calendar" element={<CalendarRoute />} />
      <Route path="/trends" element={<AnalyticsPage />} />
      <Route path="/measurements" element={<MeasurementsPage />} />
      <Route path="/settings" element={<SettingsPage />} />
      <Route path="/trainer/*" element={<TrainerWorkspace />} />
      <Route path="*" element={<Navigate to="/overview" replace />} />
    </Routes>
  );
}

function AppShell() {
  useAutoUpdate();

  return (
    <AthleteProvider>
      <BridgeProvider authenticated>
        <div className="pc-shell">
          <AppRoutes />
        </div>
      </BridgeProvider>
    </AthleteProvider>
  );
}

export function AuthGate() {
  const { t } = useTranslation();
  const session = useQuery<AuthState>({
    queryKey: ["auth", "me"],
    queryFn: () => apiClient.getAuthState(),
  });

  if (session.isPending) {
    return (
      <main className="auth-shell" aria-live="polite">
        <div className="loading-card">{t("common.loading")}</div>
      </main>
    );
  }

  if (session.isError || !session.data?.authenticated) {
    return (
      <AuthScreen
        authState={session.data}
        onAuthenticated={() => {
          void session.refetch();
        }}
      />
    );
  }

  return <AppShell />;
}

export function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <BrowserRouter>
        <AuthGate />
      </BrowserRouter>
    </QueryClientProvider>
  );
}

export default App;
