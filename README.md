# LoL AI Coach (Personal / Amigos)

Asistente de escritorio ligero (`Tauri v2` + Rust + React/TS) inspirado en **iTero**, diseñado para uso personal y grupos pequeños (SoloQ, Duo, Flex y Clash) con **costo \$0/mes** y cumplimiento estricto de las políticas de Riot Games.

## Características
- **Pipeline diario gratis (GitHub Actions):** Data Dragon (`es_MX` + `en_US`), partidas profesionales (**Leaguepedia Cargo API** + parser opcional de Oracle's Elixir CSV) y muestreo incremental de `Match-V5` (`KR`/`EUW1` Master+ para meta/builds y `LA1` Master+ + Elos locales para benchmarks).
- **Vinculación combinada de cuenta:**
  - **Vía principal (cliente abierto):** Lee `/lol-summoner/v1/current-summoner` en `127.0.0.1` (LCU API).
  - **Vía de respaldo (cliente cerrado):** Busca tu `Riot ID` (`Nombre#TAG`) vía `account-v1`.
  - Detecta si abriste otra cuenta (smurf) sin borrar tu historial previo.
- **Draft y builds dinámicas:** Scoring determinista con Empirical-Bayes (counter, sinergia, meta pro + high-Elo, maestría personal, balance AD/AP/frontline), optimizador para premades Flex/Clash y flags situacionales (resistencia AD/AP, tanques).
- **Importación segura de runas:** Gestiona únicamente una página dedicada llamada `LoLCoach`.
- **Análisis post-partida + IA híbrida:** Métricas exactas por fase (Early/Mid/Late, ganks pre-10m excluyendo 2v2 botlane, muertes de alto coste antes de objetivo) + explicaciones en español vía **Gemini API** (BYOK).
- **Seguridad:** Tus API keys viven exclusivamente en el Administrador de Credenciales de Windows (`keyring`). Sin lectura de memoria, sin desanonimizar aliados en Ranked y sin alertas tácticas en vivo.

## Guía rápida para amigos (cómo sacar tu Riot Personal API Key gratis)
1. Entra a [developer.riotgames.com](https://developer.riotgames.com/) e inicia sesión con tu cuenta de Riot.
2. Haz clic en **Register Product → Personal API Key**.
3. Describe brevemente que es una app personal no comercial de estadísticas y análisis post-partida (`Product Game Focus: League of Legends`).
4. Completa el captcha y envía. Una vez aprobada, copia tu key `RGAPI-...` y pégala en el onboarding o **Ajustes** de la app.

## Cómo activar el snapshot diario en GitHub (cuando subas el repo)
1. Crea un repositorio **público** en GitHub y sube este proyecto.
2. Ve a **Settings → Secrets and variables → Actions → New repository secret**.
3. Crea el secret `RIOT_API_KEY` con tu key personal.
4. El workflow `.github/workflows/update-snapshot.yml` generará y publicará `snapshot.db.zst` + `manifest.json` en el release `snapshot-latest` cada día (también puedes lanzarlo manualmente desde la pestaña **Actions**).
5. En la app, actualiza la URL de `manifest.json` en **Ajustes** apuntando a tu repo (`https://github.com/<TU_USUARIO>/lol-coach/releases/download/snapshot-latest/manifest.json`).

## Desarrollo local
```powershell
# Pipeline Python (tests)
py -m pytest tests/pipeline -v

# Frontend
cd apps/desktop
pnpm install
pnpm test
pnpm build

# Desktop Tauri (requiere Rust + VS C++ Build Tools)
cd apps/desktop/src-tauri
cargo test
```
