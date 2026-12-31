export interface StatShardMeta {
  id: number;
  label: string;
  short: string;
}

export const STAT_SHARDS: Record<number, StatShardMeta> = {
  5008: { id: 5008, label: "+9 Fuerza Adaptable", short: "AF" },
  5005: { id: 5005, label: "+10% Velocidad de Ataque", short: "AS" },
  5007: { id: 5007, label: "+8 Aceleración de Habilidad", short: "AH" },
  5010: { id: 5010, label: "+2% Velocidad de Movimiento", short: "MS" },
  5001: { id: 5001, label: "+10–180 Vida (según nivel)", short: "HP+" },
  5011: { id: 5011, label: "+65 Vida plana", short: "HP" },
  5013: { id: 5013, label: "+10% Tenacidad y Resistencia a Ralent.", short: "TEN" },
};

export const RUNE_TREE_NAMES: Record<number, string> = {
  8000: "Precisión",
  8100: "Dominación",
  8200: "Brujería",
  8300: "Inspiración",
  8400: "Valor",
};

export function describeStatShard(id: number): StatShardMeta {
  return STAT_SHARDS[id] ?? { id, label: `Fragmento ${id}`, short: String(id) };
}
