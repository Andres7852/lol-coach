# Google Cloud Snapshot Hosting (Opcional)

Por defecto el pipeline corre **gratis ($0/mes)** en **GitHub Actions** cada hora y publica en GitHub Releases (`snapshot-latest`).  
Solo necesitas Google Cloud si quieres un bucket privado/dedicado o usar una **Production API Key** de Riot con límites más altos.

> **Importante:** el cuello de botella real para llenar 5,000+ partidas NO es GitHub vs Google Cloud, sino el límite de la API Key personal de Riot (`20 req/s`, `100 req/2 min` ≈ `1,400` partidas nuevas/hora). Con el cron horario y `max_matches_per_region_run: 100`, GitHub Actions acumula **2,000–5,000+ partidas en 1 día** sin costo.

## Si aun así quieres desplegar en Google Cloud (Cloud Run Jobs + Cloud Scheduler + GCS)

```powershell
# 1. Variables (reemplaza por tu proyecto y bucket)
$PROJECT_ID = "tu-proyecto-gcp"
$REGION = "us-central1"
$BUCKET = "lol-coach-snapshots-$PROJECT_ID"

# 2. Crear bucket público de solo lectura para snapshot.db.zst y manifest.json
gcloud storage buckets create "gs://$BUCKET" --project="$PROJECT_ID" --location="$REGION" --uniform-bucket-level-access
gcloud storage buckets add-iam-policy-binding "gs://$BUCKET" `
  --member="allUsers" --role="roles/storage.objectViewer"

# 3. Guardar tu Riot API Key en Secret Manager
echo -n "TU_RIOT_API_KEY" | gcloud secrets create riot-api-key --data-file=- --project="$PROJECT_ID"

# 4. Ejecutar el pipeline en Cloud Run Job (imagen python:3.12-slim con pipeline/requirements.txt)
#    Al finalizar sube dist/snapshot.db.zst y dist/manifest.json a gs://$BUCKET/
# 5. En la app de escritorio: Ajustes → URL pública de manifest.json:
#    https://storage.googleapis.com/<tu-bucket>/manifest.json
```

La app de escritorio ya soporta cualquier URL HTTPS pública en `manifest.json` sin recompilar.
