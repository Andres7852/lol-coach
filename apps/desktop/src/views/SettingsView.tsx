import { useEffect, useState } from "react";
import { RefreshCw, Save, Cpu, HardDrive } from "lucide-react";
import type { AppSettings, SnapshotMeta } from "../lib/types";
import {
  compactLocalDb,
  getStorageStats,
  saveApiKeys,
  triggerSnapshotSync,
  updateSettings,
  type StorageStats,
} from "../lib/tauri";

interface SettingsViewProps {
  settings: AppSettings;
  hasRiotKey: boolean;
  hasGeminiKey: boolean;
  snapshotMeta: SnapshotMeta | null;
  lightMode: boolean;
  onToggleLightMode: (next: boolean) => void;
  onUpdated: () => Promise<void>;
}

const REGIONS = ["LA1", "LA2", "NA1", "BR1", "EUW1", "EUN1", "KR", "JP1"];

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function SettingsView({
  settings,
  hasRiotKey,
  hasGeminiKey,
  snapshotMeta,
  lightMode,
  onToggleLightMode,
  onUpdated,
}: SettingsViewProps) {
  const [region, setRegion] = useState(settings.region);
  const [flashKey, setFlashKey] = useState<"D" | "F">(settings.flash_key === "D" ? "D" : "F");
  const [manifestUrl, setManifestUrl] = useState(settings.snapshot_manifest_url);
  const [geminiModel, setGeminiModel] = useState(settings.gemini_model);
  const [riotKey, setRiotKey] = useState("");
  const [geminiKey, setGeminiKey] = useState("");
  const [status, setStatus] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [storage, setStorage] = useState<StorageStats | null>(null);

  useEffect(() => {
    void getStorageStats().then(setStorage).catch(() => setStorage(null));
  }, [snapshotMeta?.snapshot_version]);

  async function handleCompact() {
    setBusy(true);
    setStatus(null);
    try {
      const next = await compactLocalDb();
      setStorage(next);
      setStatus("Base de datos local compactada y optimizada.");
    } catch (err) {
      setStatus(`Error: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  }

  async function handleSave() {
    setBusy(true);
    setStatus(null);
    try {
      await updateSettings({
        ...settings,
        region,
        flash_key: flashKey,
        snapshot_manifest_url: manifestUrl.trim(),
        gemini_model: geminiModel.trim() || "gemini-3.5-flash",
      });
      const trimmedRiot = riotKey.trim();
      const trimmedGemini = geminiKey.trim();
      if (trimmedRiot || trimmedGemini) {
        await saveApiKeys(trimmedRiot || undefined, trimmedGemini || undefined);
        setRiotKey("");
        setGeminiKey("");
      }
      await onUpdated();
      setStatus("Ajustes guardados.");
    } catch (err) {
      setStatus(`Error: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  }

  async function handleSyncSnapshot() {
    setBusy(true);
    setStatus(null);
    try {
      const res = await triggerSnapshotSync();
      setStatus(
        res.status === "Updated"
          ? `Snapshot actualizado al parche ${res.meta?.patch}.`
          : res.status === "UpToDate"
            ? "Ya tienes el snapshot más reciente."
            : `Sin actualización (${res.reason ?? "offline"}).`
      );
      await onUpdated();
    } catch (err) {
      setStatus(`Error: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 20, maxWidth: 720 }}>
      <div>
        <h1>Ajustes</h1>
        <p className="muted" style={{ margin: "4px 0 0" }}>
          Las claves API se guardan cifradas en el Administrador de Credenciales de Windows y nunca
          se muestran en texto plano.
        </p>
      </div>

      <section className="panel" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div className="grid-2">
          <div className="field">
            <label htmlFor="st-region">Servidor principal</label>
            <select id="st-region" className="input" value={region} onChange={(e) => setRegion(e.target.value)}>
              {REGIONS.map((r) => (
                <option key={r} value={r}>
                  {r}
                </option>
              ))}
            </select>
          </div>
          <div className="field">
            <label htmlFor="st-flash">Tecla de Destello (Flash)</label>
            <select
              id="st-flash"
              className="input mono"
              value={flashKey}
              onChange={(e) => setFlashKey(e.target.value === "D" ? "D" : "F")}
            >
              <option value="F">Flash en F (F)</option>
              <option value="D">Flash en D (D)</option>
            </select>
          </div>
        </div>

        <div className="field">
          <label htmlFor="st-model">Modelo Gemini</label>
          <input
            id="st-model"
            className="input mono"
            value={geminiModel}
            onChange={(e) => setGeminiModel(e.target.value)}
          />
        </div>

        <div className="field">
          <label htmlFor="st-manifest">URL pública de manifest.json (GitHub Releases)</label>
          <input
            id="st-manifest"
            className="input mono"
            value={manifestUrl}
            onChange={(e) => setManifestUrl(e.target.value)}
          />
        </div>

        <div className="grid-2">
          <div className="field">
            <label htmlFor="st-riotkey">
              Riot API Key ({hasRiotKey ? "guardada" : "no configurada"})
            </label>
            <input
              id="st-riotkey"
              type="password"
              autoComplete="off"
              className="input mono"
              placeholder="Dejar vacío para mantener la actual"
              value={riotKey}
              onChange={(e) => setRiotKey(e.target.value)}
            />
          </div>
          <div className="field">
            <label htmlFor="st-geminikey">
              Gemini API Key ({hasGeminiKey ? "guardada" : "opcional"})
            </label>
            <input
              id="st-geminikey"
              type="password"
              autoComplete="off"
              className="input mono"
              placeholder="Dejar vacío para mantener la actual"
              value={geminiKey}
              onChange={(e) => setGeminiKey(e.target.value)}
            />
          </div>
        </div>

        <div style={{ display: "flex", gap: 10, alignItems: "center", flexWrap: "wrap" }}>
          <button type="button" className="btn btn-primary" onClick={handleSave} disabled={busy}>
            <Save size={15} />
            Guardar cambios
          </button>
          <button type="button" className="btn" onClick={handleSyncSnapshot} disabled={busy}>
            <RefreshCw size={15} />
            Actualizar snapshot ({snapshotMeta ? snapshotMeta.patch : "sin datos"})
          </button>
        </div>

        {status && <p className="muted" style={{ margin: 0 }}>{status}</p>}
      </section>

      <section className="panel" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div className="panel-header" style={{ marginBottom: 0 }}>
          <h3 style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Cpu size={18} style={{ color: "var(--accent)" }} />
            Rendimiento (optimizado para 8 GB de RAM)
          </h3>
          <button
            type="button"
            className={`btn ${lightMode ? "btn-primary" : ""}`}
            onClick={() => onToggleLightMode(!lightMode)}
          >
            {lightMode ? "Modo Ligero: ACTIVO" : "Activar Modo Ligero"}
          </button>
        </div>
        <p className="muted" style={{ margin: 0, fontSize: 13 }}>
          El modo ligero desactiva efectos 3D, glows y animaciones de fondo para reducir aún más el
          uso de RAM y GPU mientras juegas League of Legends.
        </p>
        {storage && (
          <div className="grid-3">
            <div>
              <span className="stat-label">user.db (tu historial)</span>
              <div className="mono" style={{ fontSize: 16, fontWeight: 600 }}>
                {formatBytes(storage.user_db_bytes)}
              </div>
              <span className="subtle mono" style={{ fontSize: 11 }}>
                {storage.cached_matches} partidas · {storage.mastery_count} maestrías
              </span>
            </div>
            <div>
              <span className="stat-label">snapshot.db (meta/pro)</span>
              <div className="mono" style={{ fontSize: 16, fontWeight: 600 }}>
                {formatBytes(storage.snapshot_db_bytes)}
              </div>
              <span className="subtle mono" style={{ fontSize: 11 }}>
                Solo lectura · Ultra-rápida
              </span>
            </div>
            <div style={{ display: "flex", alignItems: "center" }}>
              <button type="button" className="btn" onClick={() => void handleCompact()} disabled={busy}>
                <HardDrive size={14} />
                Compactar BD
              </button>
            </div>
          </div>
        )}
      </section>
    </div>
  );
}
