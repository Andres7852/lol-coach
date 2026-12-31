import { lazy, Suspense, useCallback, useEffect, useMemo, useState } from "react";
import { Sidebar, type NavTab } from "./components/Sidebar";
import { ConnectionBadge } from "./components/ConnectionBadge";
import { OnboardingModal } from "./components/OnboardingModal";
import { HomeView } from "./views/HomeView";
import { DraftView } from "./views/DraftView";
import { FriendsView } from "./views/FriendsView";
import { SettingsView } from "./views/SettingsView";

const TierListView = lazy(() => import("./views/TierListView").then((m) => ({ default: m.TierListView })));
const ChampionPoolView = lazy(() => import("./views/ChampionPoolView").then((m) => ({ default: m.ChampionPoolView })));
const ReviewView = lazy(() => import("./views/ReviewView").then((m) => ({ default: m.ReviewView })));

const LIGHT_MODE_KEY = "lolcoach_light_mode";
import {
  acceptLcuAccount,
  getBootstrap,
  getChampionCatalog,
  getLoadoutAssets,
  listMatchesPage,
  onChampSelectUpdated,
  onGameEnded,
  onLcuPhaseChanged,
  onSyncProgress,
  syncActiveHistory,
  updateSettings,
  type LoadoutAssets,
} from "./lib/tauri";
import { buildChampionIndex, SPOTLIGHT_CHAMPIONS } from "./lib/champions";
import type {
  BootstrapPayload,
  ChampionCatalogEntry,
  FriendEntry,
  SanitizedChampSelect,
  SyncProgressEvent,
} from "./lib/types";

export function App() {
  const [tab, setTab] = useState<NavTab>("home");
  const [data, setData] = useState<BootstrapPayload | null>(null);
  const [catalog, setCatalog] = useState<ChampionCatalogEntry[]>(SPOTLIGHT_CHAMPIONS);
  const [loadoutAssets, setLoadoutAssets] = useState<LoadoutAssets | null>(null);
  const [liveSession, setLiveSession] = useState<SanitizedChampSelect | null>(null);
  const [showOnboarding, setShowOnboarding] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [syncProgress, setSyncProgress] = useState<SyncProgressEvent | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [lightMode, setLightMode] = useState<boolean>(() => {
    try {
      return window.localStorage.getItem(LIGHT_MODE_KEY) === "1";
    } catch {
      return false;
    }
  });

  useEffect(() => {
    document.body.classList.toggle("light-mode", lightMode);
    try {
      window.localStorage.setItem(LIGHT_MODE_KEY, lightMode ? "1" : "0");
    } catch {
      // Ignore storage errors in restricted contexts.
    }
  }, [lightMode]);

  const championIndex = useMemo(() => buildChampionIndex(catalog), [catalog]);

  const loadCatalog = useCallback(async () => {
    try {
      const [entries, assets] = await Promise.all([
        getChampionCatalog(),
        getLoadoutAssets().catch(() => null),
      ]);
      if (entries.length > 0) setCatalog(entries);
      if (assets) setLoadoutAssets(assets);
    } catch {
      // Keep spotlight fallback if offline on first launch.
    }
  }, []);

  const loadBootstrap = useCallback(async () => {
    try {
      const payload = await getBootstrap();
      setData(payload);
      if (!payload.settings.onboarding_done && payload.account_state.state === "Unlinked") {
        setShowOnboarding(true);
      }
      setError(null);
    } catch (err) {
      setError(String(err));
    }
  }, []);

  useEffect(() => {
    void loadBootstrap();
    void loadCatalog();
    let cancelled = false;
    const unlisteners: Array<() => void> = [];
    const register = (p: Promise<() => void>) => {
      void p.then((fn) => {
        if (cancelled) fn();
        else unlisteners.push(fn);
      });
    };

    register(onSyncProgress((ev) => setSyncProgress(ev)));
    register(
      onLcuPhaseChanged((phase) => {
        setData((prev) => (prev ? { ...prev, gameflow_phase: phase } : prev));
        if (phase === "ChampSelect") {
          setTab("live-draft");
        } else if (phase !== "ChampSelect") {
          setLiveSession(null);
          setTab((curr) => (curr === "live-draft" ? "home" : curr));
        }
      })
    );
    register(
      onChampSelectUpdated((session) => {
        setLiveSession(session);
        if (session) setTab("live-draft");
      })
    );
    register(
      onGameEnded(() => {
        void loadBootstrap();
      })
    );

    return () => {
      cancelled = true;
      for (const fn of unlisteners) fn();
    };
  }, [loadBootstrap, loadCatalog]);

  async function handleSync() {
    setSyncing(true);
    setSyncProgress(null);
    setError(null);
    try {
      await syncActiveHistory(0, 30);
      await loadBootstrap();
      await loadCatalog();
    } catch (err) {
      setError(String(err));
    } finally {
      setSyncing(false);
      setSyncProgress(null);
    }
  }

  async function handleLoadMore() {
    if (!data) return;
    setSyncing(true);
    setError(null);
    try {
      await syncActiveHistory(data.recent_matches.length, 20);
      const next = await listMatchesPage(data.recent_matches.length + 20, 0);
      setData({ ...data, recent_matches: next });
    } catch (err) {
      setError(String(err));
    } finally {
      setSyncing(false);
    }
  }

  async function handleSwitchToLcu() {
    if (!data) return;
    try {
      await acceptLcuAccount(data.settings.region);
      await loadBootstrap();
    } catch (err) {
      setError(String(err));
    }
  }

  async function handleChangeFlashKey(nextKey: "D" | "F") {
    if (!data) return;
    const nextSettings = { ...data.settings, flash_key: nextKey };
    setData({ ...data, settings: nextSettings });
    try {
      await updateSettings(nextSettings);
    } catch (err) {
      setError(String(err));
    }
  }

  function handleFriendsChange(next: FriendEntry[]) {
    if (!data) return;
    setData({ ...data, friends: next });
  }

  if (!data) {
    return (
      <div style={{ display: "grid", placeItems: "center", height: "100%" }}>
        <p className="muted">{error ?? "Cargando LoL AI Coach..."}</p>
      </div>
    );
  }

  const liveDraftActive =
    data.gameflow_phase === "ChampSelect" || liveSession !== null;

  return (
    <div className="app-shell">
      <Sidebar
        active={tab}
        onSelect={setTab}
        patchLabel={data.snapshot_meta?.patch ?? "local"}
        liveDraftActive={liveDraftActive}
      />
      <div className="main-area">
        <header className="topbar">
          <ConnectionBadge
            accountState={data.account_state}
            gameflowPhase={data.gameflow_phase}
          />
          <span className="mono subtle" style={{ fontSize: 12 }}>
            {data.settings.region} · {data.snapshot_meta ? `snap ${data.snapshot_meta.patch}` : "sin snapshot"}
          </span>
        </header>

        <main className="content">
          {error && (
            <div className="banner">
              <span>{error}</span>
            </div>
          )}

          {data.account_state.state === "Mismatch" && (
            <div className="banner">
              <span>
                Tienes abierta <strong>{data.account_state.lcu.game_name}#{data.account_state.lcu.tag_line}</strong>{" "}
                en LoL, distinta de tu cuenta guardada (<strong>{data.account_state.saved.riot_id}</strong>).
                Tu historial guardado se conserva intacto.
              </span>
              <button type="button" className="btn btn-primary" onClick={handleSwitchToLcu}>
                Cambiar a esta cuenta
              </button>
            </div>
          )}

          <div key={tab} className="view-enter">
            {tab === "home" && (
              <HomeView
                accountState={data.account_state}
                profile={data.profile}
                masteries={data.top_masteries}
                matches={data.recent_matches}
                championIndex={championIndex}
                hasRiotKey={data.has_riot_key}
                syncing={syncing}
                syncProgress={syncProgress}
                onSync={handleSync}
                onLoadMore={handleLoadMore}
                onOpenOnboarding={() => setShowOnboarding(true)}
              />
            )}

            {tab === "live-draft" && (
              <DraftView
                mode="live"
                gameflowPhase={data.gameflow_phase}
                liveSession={liveSession}
                championIndex={championIndex}
                loadoutAssets={loadoutAssets}
                flashKey={data.settings.flash_key === "D" ? "D" : "F"}
                onChangeFlashKey={handleChangeFlashKey}
              />
            )}

            {tab === "draft" && (
              <DraftView
                mode="simulator"
                gameflowPhase={data.gameflow_phase}
                liveSession={null}
                championIndex={championIndex}
                loadoutAssets={loadoutAssets}
                flashKey={data.settings.flash_key === "D" ? "D" : "F"}
                onChangeFlashKey={handleChangeFlashKey}
              />
            )}

            {tab === "tierlist" && (
              <Suspense fallback={<p className="muted">Cargando Tier List...</p>}>
                <TierListView
                  championIndex={championIndex}
                  loadoutAssets={loadoutAssets}
                  flashKey={data.settings.flash_key === "D" ? "D" : "F"}
                />
              </Suspense>
            )}

            {tab === "pool" && (
              <Suspense fallback={<p className="muted">Cargando Champion Pool...</p>}>
                <ChampionPoolView championIndex={championIndex} />
              </Suspense>
            )}

            {tab === "review" && (
              <Suspense fallback={<p className="muted">Cargando Post-Partida...</p>}>
                <ReviewView
                  profile={data.profile}
                  matches={data.recent_matches}
                  championIndex={championIndex}
                />
              </Suspense>
            )}

            {tab === "friends" && (
              <FriendsView
                defaultRegion={data.settings.region}
                friends={data.friends}
                onChange={handleFriendsChange}
              />
            )}

            {tab === "settings" && (
              <SettingsView
                settings={data.settings}
                hasRiotKey={data.has_riot_key}
                hasGeminiKey={data.has_gemini_key}
                snapshotMeta={data.snapshot_meta}
                lightMode={lightMode}
                onToggleLightMode={setLightMode}
                onUpdated={async () => {
                  await loadBootstrap();
                  await loadCatalog();
                }}
              />
            )}
          </div>
        </main>
      </div>

      {showOnboarding && (
        <OnboardingModal
          defaultRegion={data.settings.region}
          accountState={data.account_state}
          onComplete={async () => {
            setShowOnboarding(false);
            await loadBootstrap();
            await loadCatalog();
          }}
          onClose={() => setShowOnboarding(false)}
        />
      )}
    </div>
  );
}
export default App;
