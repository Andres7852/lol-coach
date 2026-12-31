import { useCallback, useEffect, useMemo, useState } from "react";
import { Sidebar, type NavTab } from "./components/Sidebar";
import { ConnectionBadge } from "./components/ConnectionBadge";
import { OnboardingModal } from "./components/OnboardingModal";
import { HomeView } from "./views/HomeView";
import { DraftView } from "./views/DraftView";
import { FriendsView } from "./views/FriendsView";
import { SettingsView } from "./views/SettingsView";
import {
  acceptLcuAccount,
  getBootstrap,
  getChampionCatalog,
  listMatchesPage,
  onSyncProgress,
  syncActiveHistory,
} from "./lib/tauri";
import { buildChampionIndex, SPOTLIGHT_CHAMPIONS } from "./lib/champions";
import type {
  BootstrapPayload,
  ChampionCatalogEntry,
  FriendEntry,
  SyncProgressEvent,
} from "./lib/types";

export function App() {
  const [tab, setTab] = useState<NavTab>("home");
  const [data, setData] = useState<BootstrapPayload | null>(null);
  const [catalog, setCatalog] = useState<ChampionCatalogEntry[]>(SPOTLIGHT_CHAMPIONS);
  const [showOnboarding, setShowOnboarding] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [syncProgress, setSyncProgress] = useState<SyncProgressEvent | null>(null);
  const [error, setError] = useState<string | null>(null);

  const championIndex = useMemo(() => buildChampionIndex(catalog), [catalog]);

  const loadCatalog = useCallback(async () => {
    try {
      const entries = await getChampionCatalog();
      if (entries.length > 0) setCatalog(entries);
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
    let unlisten: (() => void) | undefined;
    void onSyncProgress((ev) => setSyncProgress(ev)).then((fn) => {
      if (cancelled) {
        fn();
      } else {
        unlisten = fn;
      }
    });
    return () => {
      cancelled = true;
      if (unlisten) unlisten();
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

  return (
    <div className="app-shell">
      <Sidebar
        active={tab}
        onSelect={setTab}
        patchLabel={data.snapshot_meta?.patch ?? "local"}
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

            {tab === "draft" && (
              <DraftView gameflowPhase={data.gameflow_phase} championIndex={championIndex} />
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
