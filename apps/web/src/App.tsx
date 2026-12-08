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
  NavLink,
  Navigate,
  Outlet,
  Route,
  Routes,
  useLocation,
  useNavigate,
} from "react-router-dom";

import { AuthScreen } from "./components/AuthScreen";
import { RidePage } from "./features/ride/RidePage";
import { useAutoUpdate } from "./hooks/useAutoUpdate";
import { apiClient, type AuthState } from "./lib/api";
import {
  changeAppLanguage,
  SUPPORTED_LANGUAGES,
} from "./lib/i18n";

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

export function TrainerTabPane({ tab }: { tab: TrainerTab }) {
  const { t } = useTranslation();
  return (
    <section className="trainer-pane" data-tab={tab}>
      <h2>{t(`trainer.${tab}`)}</h2>
      <p>{t("trainer.subtitle")}</p>
    </section>
  );
}

export function TrainerWorkspace() {
  const { t } = useTranslation();
  const location = useLocation();
  const tab: TrainerTab = location.pathname.endsWith("/routes")
    ? "routes"
    : location.pathname.endsWith("/bridge")
      ? "bridge"
      : "ride";

  return (
    <main
      className="destination trainer-workspace"
      data-testid="trainer-workspace"
      data-tab={tab}
    >
      <header className="destination-header">
        <p className="eyebrow">{t("nav.trainer")}</p>
        <h1>{t("trainer.title")}</h1>
        <p>{t("trainer.subtitle")}</p>
      </header>
      <nav className="segmented-nav" aria-label={t("trainer.title")}>
        {TRAINER_TABS.map((trainerTab) => (
          <Link
            key={trainerTab}
            to={`/trainer/${trainerTab}`}
            className={
              tab === trainerTab ? "segment-button active" : "segment-button"
            }
            aria-current={tab === trainerTab ? "page" : undefined}
          >
            {t(`trainer.${trainerTab}`)}
          </Link>
        ))}
      </nav>
      {tab !== "ride" ? <TrainerTabPane tab={tab} /> : null}
      <Outlet />
    </main>
  );
}

interface PageProps {
  pageKey:
    | "overview"
    | "workouts"
    | "calendar"
    | "trends"
    | "measurements"
    | "settings";
}

export function DestinationPage({ pageKey }: PageProps) {
  const { t } = useTranslation();
  return (
    <main className="destination">
      <header className="destination-header">
        <p className="eyebrow">{t("app.name")}</p>
        <h1>{t(`pages.${pageKey}.title`)}</h1>
        <p>{t(`pages.${pageKey}.subtitle`)}</p>
      </header>
    </main>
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
      <Route path="/overview" element={<DestinationPage pageKey="overview" />} />
      <Route path="/workouts" element={<DestinationPage pageKey="workouts" />} />
      <Route path="/calendar" element={<DestinationPage pageKey="calendar" />} />
      <Route path="/trends" element={<DestinationPage pageKey="trends" />} />
      <Route
        path="/measurements"
        element={<DestinationPage pageKey="measurements" />}
      />
      <Route path="/settings" element={<DestinationPage pageKey="settings" />} />
      <Route path="/trainer" element={<TrainerWorkspace />}>
        <Route index element={<Navigate to="ride" replace />} />
        <Route path="ride" element={<RidePage authenticated />} />
        <Route path="routes" element={null} />
        <Route path="bridge" element={null} />
      </Route>
      <Route path="*" element={<Navigate to="/overview" replace />} />
    </Routes>
  );
}

function LanguageToggle() {
  const { t, i18n } = useTranslation();
  return (
    <div className="language-toggle compact" aria-label={t("common.language")}>
      {SUPPORTED_LANGUAGES.map((language) => (
        <button
          type="button"
          className={
            i18n.resolvedLanguage === language ||
            i18n.language?.startsWith(language)
              ? "language-button active"
              : "language-button"
          }
          aria-pressed={i18n.resolvedLanguage === language}
          onClick={() => void changeAppLanguage(language)}
          key={language}
        >
          {language === "fr-CA" ? "FR" : "EN"}
        </button>
      ))}
    </div>
  );
}

function AppShell({ authState }: { authState: AuthState }) {
  const { t } = useTranslation();
  useAutoUpdate();

  return (
    <div className="app-shell">
      <header className="app-header">
        <Link className="brand app-brand" to="/overview">
          <span className="brand-mark" aria-hidden="true" />
          <strong>{t("app.name")}</strong>
        </Link>
        <nav className="primary-nav" aria-label={t("nav.overview")}>
          <NavLink to="/overview">{t("nav.overview")}</NavLink>
          <NavLink to="/calendar">{t("nav.calendar")}</NavLink>
          <NavLink to="/workouts">{t("nav.workouts")}</NavLink>
          <NavLink to="/trends">{t("nav.trends")}</NavLink>
          <NavLink to="/measurements">{t("nav.measurements")}</NavLink>
          <NavLink to="/trainer/ride">{t("nav.trainer")}</NavLink>
          <NavLink to="/settings">{t("nav.settings")}</NavLink>
        </nav>
        <LanguageToggle />
      </header>
      <AppRoutes />
    </div>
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

  return <AppShell authState={session.data} />;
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
