import { Home, Swords, Radio, Users, Settings } from "lucide-react";

export type NavTab = "home" | "live-draft" | "draft" | "friends" | "settings";

interface SidebarProps {
  active: NavTab;
  onSelect: (tab: NavTab) => void;
  patchLabel: string;
  liveDraftActive: boolean;
}

export function Sidebar({ active, onSelect, patchLabel, liveDraftActive }: SidebarProps) {
  return (
    <aside className="sidebar">
      <div>
        <div className="brand">
          <div className="brand-mark">LC</div>
          <div>
            <span className="brand-title">LoL AI Coach</span>
            <span className="brand-sub">parche {patchLabel}</span>
          </div>
        </div>
        <nav className="nav-list" aria-label="Navegación principal">
          <button
            type="button"
            className={`nav-item ${active === "home" ? "active" : ""}`}
            onClick={() => onSelect("home")}
          >
            <Home size={17} />
            <span>Resumen</span>
          </button>

          {liveDraftActive && (
            <button
              type="button"
              className={`nav-item nav-live ${active === "live-draft" ? "active" : ""}`}
              onClick={() => onSelect("live-draft")}
            >
              <Radio size={17} />
              <span>Draft en vivo</span>
              <span className="dot live" style={{ marginLeft: "auto" }} />
            </button>
          )}

          <button
            type="button"
            className={`nav-item ${active === "draft" ? "active" : ""}`}
            onClick={() => onSelect("draft")}
          >
            <Swords size={17} />
            <span>Simulador / Builds</span>
          </button>

          <button
            type="button"
            className={`nav-item ${active === "friends" ? "active" : ""}`}
            onClick={() => onSelect("friends")}
          >
            <Users size={17} />
            <span>Amigos Flex</span>
          </button>

          <button
            type="button"
            className={`nav-item ${active === "settings" ? "active" : ""}`}
            onClick={() => onSelect("settings")}
          >
            <Settings size={17} />
            <span>Ajustes</span>
          </button>
        </nav>
      </div>
      <div className="subtle" style={{ padding: "8px 10px", fontSize: 11 }}>
        Cumple políticas Riot · Sin lectura de memoria
      </div>
    </aside>
  );
}
