import { useState } from "react";
import type { ActiveAccountState } from "../lib/types";
import { acceptLcuAccount, linkAccountByRiotId, saveApiKeys } from "../lib/tauri";

interface OnboardingModalProps {
  defaultRegion: string;
  accountState: ActiveAccountState;
  onComplete: () => Promise<void>;
  onClose: () => void;
}

const REGIONS = ["LA1", "LA2", "NA1", "BR1", "EUW1", "EUN1", "KR", "JP1"];

export function OnboardingModal({
  defaultRegion,
  accountState,
  onComplete,
  onClose,
}: OnboardingModalProps) {
  const [region, setRegion] = useState(defaultRegion || "LA1");
  const [riotId, setRiotId] = useState("");
  const [riotKey, setRiotKey] = useState("");
  const [geminiKey, setGeminiKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const lcuDetected = accountState.state === "VerifiedLcu" || accountState.state === "Mismatch";

  async function handleSave() {
    setError(null);
    setBusy(true);
    try {
      await saveApiKeys(riotKey.trim() || undefined, geminiKey.trim() || undefined);
      if (lcuDetected && !riotId.trim()) {
        await acceptLcuAccount(region);
      } else if (riotId.trim()) {
        await linkAccountByRiotId(region, riotId.trim());
      } else {
        throw new Error("Abre el cliente de LoL o escribe tu Riot ID (Nombre#TAG).");
      }
      await onComplete();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label="Configuración inicial">
      <div className="modal-card">
        <h2>Configura tu cuenta</h2>
        <p className="muted" style={{ marginTop: 6, marginBottom: 18 }}>
          La app usa tu <strong>cliente de LoL abierto</strong> como verificación principal y tu{" "}
          <strong>Riot ID</strong> como respaldo cuando está cerrado. Tus claves se guardan en el
          Administrador de Credenciales de Windows.
        </p>

        <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
          <div className="grid-2">
            <div className="field">
              <label htmlFor="ob-region">Servidor</label>
              <select
                id="ob-region"
                className="input"
                value={region}
                onChange={(e) => setRegion(e.target.value)}
              >
                {REGIONS.map((r) => (
                  <option key={r} value={r}>
                    {r}
                  </option>
                ))}
              </select>
            </div>
            <div className="field">
              <label htmlFor="ob-riotid">
                Riot ID {lcuDetected ? "(opcional, LCU detectado)" : "(Nombre#TAG)"}
              </label>
              <input
                id="ob-riotid"
                className="input"
                placeholder="TuNombre#LAN"
                value={riotId}
                onChange={(e) => setRiotId(e.target.value)}
              />
            </div>
          </div>

          <div className="field">
            <label htmlFor="ob-riotkey">Riot Personal API Key (developer.riotgames.com)</label>
            <input
              id="ob-riotkey"
              type="password"
              autoComplete="off"
              className="input mono"
              placeholder="RGAPI-..."
              value={riotKey}
              onChange={(e) => setRiotKey(e.target.value)}
            />
          </div>

          <div className="field">
            <label htmlFor="ob-geminikey">Gemini API Key (opcional, para explicaciones IA en español)</label>
            <input
              id="ob-geminikey"
              type="password"
              autoComplete="off"
              className="input mono"
              placeholder="AIza..."
              value={geminiKey}
              onChange={(e) => setGeminiKey(e.target.value)}
            />
          </div>

          {error && (
            <div className="banner" style={{ marginBottom: 0 }}>
              <span>{error}</span>
            </div>
          )}

          <div style={{ display: "flex", justifyContent: "flex-end", gap: 10, marginTop: 6 }}>
            <button type="button" className="btn" onClick={onClose} disabled={busy}>
              Más tarde
            </button>
            <button type="button" className="btn btn-primary" onClick={handleSave} disabled={busy}>
              {busy ? "Verificando..." : "Guardar y vincular"}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
