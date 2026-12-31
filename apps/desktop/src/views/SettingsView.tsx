import { useState } from "react";
import { RefreshCw, Save } from "lucide-react";
import type { AppSettings, SnapshotMeta } from "../lib/types";
import { saveApiKeys, triggerSnapshotSync, updateSettings } from "../lib/tauri";

interface SettingsViewProps {
  settings: AppSettings;
  hasRiotKey: boolean;
  hasGeminiKey: boolean;
  snapshotMeta: SnapshotMeta | null;
  onUpdated: () => Promise<void>;
}

const REGIONS = ["LA1", "LA2", "NA1", "BR1", "EUW1", "EUN1", "KR", "JP1"];

export function SettingsView({
  settings,
  hasRiotKey,
  hasGeminiKey,
  snapshotMeta,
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
    </div>
  );
}
