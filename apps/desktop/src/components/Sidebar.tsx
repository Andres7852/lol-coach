import { Home, Swords, Users, Settings } from "lucide-react";

export type NavTab = "home" | "draft" | "friends" | "settings";

interface SidebarProps {
  active: NavTab;
  onSelect: (tab: NavTab) => void;
  patchLabel: string;
}

const ITEMS: Array<{ id: NavTab; label: string; icon: typeof Home }> = [
  { id: "home", label: "Resumen", icon: Home },
  { id: "draft", label: "Draft en vivo", icon: Swords },
  { id: "friends", label: "Amigos Flex", icon: Users },
  { id: "settings", label: "Ajustes", icon: Settings },
];

export function Sidebar({ active, onSelect, patchLabel }: SidebarProps) {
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
          {ITEMS.map(({ id, label, icon: Icon }) => (
            <button
              key={id}
              type="button"
              className={`nav-item ${active === id ? "active" : ""}`}
              onClick={() => onSelect(id)}
            >
              <Icon size={17} />
              <span>{label}</span>
            </button>
          ))}
        </nav>
      </div>
      <div className="subtle" style={{ padding: "8px 10px", fontSize: 11 }}>
        Cumple políticas Riot · Sin lectura de memoria
      </div>
    </aside>
  );
}
