import { useState } from "react";
import { Plus, RefreshCw, Trash2 } from "lucide-react";
import type { FriendEntry } from "../lib/types";
import { removeFriend, saveFriend, syncFriendChampionPool } from "../lib/tauri";

interface FriendsViewProps {
  defaultRegion: string;
  friends: FriendEntry[];
  onChange: (next: FriendEntry[]) => void;
}

import { formatRole } from "../lib/format";

const ROLES = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];

export function FriendsView({ defaultRegion, friends, onChange }: FriendsViewProps) {
  const [riotId, setRiotId] = useState("");
  const [role, setRole] = useState("JUNGLE");
  const [busyId, setBusyId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function handleAdd() {
    if (!riotId.trim().includes("#")) {
      setError("Escribe el Riot ID completo con formato Nombre#TAG.");
      return;
    }
    setError(null);
    try {
      const updated = await saveFriend({
        riot_id: riotId.trim(),
        puuid: null,
        region: defaultRegion,
        preferred_roles: [role],
        cached_pool_json: "[]",
        last_synced: null,
      });
      onChange(updated);
      setRiotId("");
    } catch (err) {
      setError(String(err));
    }
  }

  async function handleSync(friend: FriendEntry) {
    setBusyId(friend.riot_id);
    setError(null);
    try {
      const synced = await syncFriendChampionPool(
        friend.riot_id,
        friend.region,
        friend.preferred_roles
      );
      onChange(friends.map((f) => (f.riot_id === friend.riot_id ? synced : f)));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusyId(null);
    }
  }

  async function handleDelete(id: string) {
    try {
      const next = await removeFriend(id);
      onChange(next);
    } catch (err) {
      setError(String(err));
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 20 }}>
      <div>
        <h1>Amigos Flex / Clash</h1>
        <p className="muted" style={{ margin: "4px 0 0" }}>
          Solo los Riot IDs guardados aquí y presentes en tu sala de party se muestran por nombre en
          el draft para cruzar sinergias y flex picks.
        </p>
      </div>

      <section className="panel">
        <div style={{ display: "flex", gap: 10, alignItems: "flex-end", flexWrap: "wrap" }}>
          <div className="field" style={{ flex: 1, minWidth: 220 }}>
            <label htmlFor="fr-riotid">Riot ID del amigo</label>
            <input
              id="fr-riotid"
              className="input"
              placeholder="Amigo#LAN"
              value={riotId}
              onChange={(e) => setRiotId(e.target.value)}
            />
          </div>
          <div className="field" style={{ minWidth: 140 }}>
            <label htmlFor="fr-role">Rol principal</label>
            <select id="fr-role" className="input" value={role} onChange={(e) => setRole(e.target.value)}>
              {ROLES.map((r) => (
                <option key={r} value={r}>
                  {formatRole(r)}
                </option>
              ))}
            </select>
          </div>
          <button type="button" className="btn btn-primary" onClick={handleAdd}>
            <Plus size={15} />
            Agregar
          </button>
        </div>
        {error && (
          <div className="banner" style={{ marginTop: 12, marginBottom: 0 }}>
            <span>{error}</span>
          </div>
        )}
      </section>

      <section className="panel">
        {friends.length === 0 ? (
          <p className="muted">Aún no has agregado compañeros de Duo/Flex/Clash.</p>
        ) : (
          <table className="table-clean">
            <thead>
              <tr>
                <th>Riot ID</th>
                <th>Región</th>
                <th>Roles</th>
                <th>Pool cacheado</th>
                <th>Acciones</th>
              </tr>
            </thead>
            <tbody>
              {friends.map((f) => {
                let poolLen = 0;
                try {
                  poolLen = (JSON.parse(f.cached_pool_json) as unknown[]).length;
                } catch {
                  poolLen = 0;
                }
                return (
                  <tr key={f.riot_id}>
                    <td>
                      <strong>{f.riot_id}</strong>
                    </td>
                    <td className="mono muted">{f.region}</td>
                    <td className="mono">{f.preferred_roles.map(formatRole).join(", ")}</td>
                    <td className="mono">{poolLen} champs</td>
                    <td style={{ display: "flex", gap: 8 }}>
                      <button
                        type="button"
                        className="btn"
                        disabled={busyId === f.riot_id}
                        onClick={() => handleSync(f)}
                      >
                        <RefreshCw size={13} />
                        {busyId === f.riot_id ? "..." : "Sync pool"}
                      </button>
                      <button
                        type="button"
                        className="btn btn-danger"
                        onClick={() => handleDelete(f.riot_id)}
                        aria-label={`Eliminar ${f.riot_id}`}
                      >
                        <Trash2 size={13} />
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </section>
    </div>
  );
}
