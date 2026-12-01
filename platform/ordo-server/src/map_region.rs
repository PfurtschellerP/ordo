//! The map region of each incident (MAP-8, ADR-0057, ADR-0062, ADR-0121): areas cut from a
//! PMTiles world map, by URL or from a file, each around a centre with a radius, into
//! `<map dir>/<incident ULID>/<area ULID>.pmtiles`; their union in
//! `<map dir>/<incident ULID>.pmtiles`, written anew after each cut and removal. One cut at a
//! time on a server; a new file replaces the old one only when complete. Devices read the
//! union with a ticket they ask for over their sync connection, so a region reaches only the
//! people of its incident.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use axum::extract::{Path as UrlPath, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use ordo_core::{IncidentId, Ulid};
use ordo_sync::message::{MapArea, MapRegion, MapRegionRequest, MapRegionState};
use pmtiles::{
    AsyncBackend, AsyncPmTilesReader, Compression, HashMapCache, PmTilesWriter, TileCoord, TileId,
};
use serde::{Deserialize, Serialize};

use crate::app::App;

/// Radius limits in metres.
pub const RADIUS_M: std::ops::RangeInclusive<u32> = 1_000..=50_000;
/// Tiles fetched at the same time.
const PARALLEL: usize = 16;
/// Metres per degree of latitude.
const M_PER_DEGREE: f64 = 111_320.0;
/// How long a ticket to read a region is valid (asked anew on every connection).
const TICKET_TTL: Duration = Duration::from_secs(12 * 3600);
/// Most tickets kept at once (old ones are dropped first).
const MAX_TICKETS: usize = 10_000;
/// Longest place name kept for an area.
const MAX_LABEL: usize = 200;

/// What the server remembers of an area next to its file.
#[derive(Serialize, Deserialize)]
struct Remembered {
    area: MapRegionRequest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    at: u64,
}

/// The regions of all incidents and the cutting of a new area.
pub struct MapJob {
    dir: PathBuf,
    source: Option<String>,
    /// The incident (ULID) of the running or last cut, and its state.
    current: Mutex<Option<(Ulid, MapRegion)>>,
    done: AtomicU64,
    /// Held while areas are removed or a union is written, so they never overlap.
    writing: tokio::sync::Mutex<()>,
    /// Tickets to read a region: token → incident and expiry.
    tickets: Mutex<HashMap<String, (Ulid, Instant)>>,
}

impl MapJob {
    /// The regions in `dir`, cut from `source` (a URL or a path; none: the Protomaps build
    /// of the day before).
    pub fn new(dir: PathBuf, source: Option<String>) -> Self {
        Self {
            dir,
            source,
            current: Mutex::new(None),
            done: AtomicU64::new(0),
            writing: tokio::sync::Mutex::new(()),
            tickets: Mutex::new(HashMap::new()),
        }
    }

    /// The region file of an incident: the union of its areas.
    pub fn file(&self, incident: Ulid) -> PathBuf {
        self.dir.join(format!("{incident}.pmtiles"))
    }

    /// The directory of an incident's areas.
    fn area_dir(&self, incident: Ulid) -> PathBuf {
        self.dir.join(incident.to_string())
    }

    /// The file of one area.
    fn area_file(&self, incident: Ulid, area: Ulid) -> PathBuf {
        self.area_dir(incident).join(format!("{area}.pmtiles"))
    }

    fn sidecar(file: &Path) -> PathBuf {
        file.with_extension("json")
    }

    /// The areas of an incident on disk, newest first: those with a file and what the
    /// server remembers of it.
    fn areas(&self, incident: Ulid) -> Vec<(Ulid, Remembered, u64)> {
        let Ok(entries) = std::fs::read_dir(self.area_dir(incident)) else {
            return Vec::new();
        };
        let mut areas: Vec<_> = entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let path = e.path();
                if path.extension()? != "pmtiles" {
                    return None;
                }
                let id: Ulid = path.file_stem()?.to_str()?.parse().ok()?;
                let bytes = e.metadata().ok()?.len();
                let remembered: Remembered =
                    serde_json::from_slice(&std::fs::read(Self::sidecar(&path)).ok()?).ok()?;
                Some((id, remembered, bytes))
            })
            .collect();
        areas.sort_by_key(|a| std::cmp::Reverse((a.1.at, a.0)));
        areas
    }

    /// The region on disk: its areas, and the union's size and time.
    fn on_disk(&self, incident: Ulid) -> MapRegion {
        let areas: Vec<MapArea> = self
            .areas(incident)
            .into_iter()
            .map(|(id, r, bytes)| MapArea {
                id: id.to_string(),
                area: r.area,
                label: r.label,
                bytes,
                at: r.at,
            })
            .collect();
        if areas.is_empty() {
            return MapRegion::default();
        }
        let union = std::fs::metadata(self.file(incident)).ok();
        MapRegion {
            state: MapRegionState::Ready,
            bytes: union.as_ref().map(std::fs::Metadata::len),
            at: union.as_ref().and_then(modified_ms),
            areas,
            ..MapRegion::default()
        }
    }

    // [impl->dsn~map-region~3]
    /// The state of an incident's region with its areas, and the progress of a running cut.
    pub fn state(&self, incident: &IncidentId) -> MapRegion {
        let id = incident.ulid();
        let current = self.current.lock().expect("map job lock").clone();
        let mut state = self.on_disk(id);
        if let Some((of, cut)) = current
            && of == id
        {
            match cut.state {
                MapRegionState::Running => {
                    state.state = MapRegionState::Running;
                    state.area = cut.area;
                    state.total = cut.total;
                    state.done = Some(self.done.load(Ordering::Relaxed));
                }
                MapRegionState::Failed => {
                    state.state = MapRegionState::Failed;
                    state.error = cut.error;
                }
                MapRegionState::None | MapRegionState::Ready => {}
            }
        }
        state.incident = Some(incident.clone());
        state
    }

    // [impl->dsn~map-region~3]
    /// Starts cutting `area` for `incident` as a new area, unless a cut is running on the
    /// server; returns the incident's state.
    pub fn start(
        self: &Arc<Self>,
        incident: &IncidentId,
        area: MapRegionRequest,
        label: Option<String>,
        now_ms: u64,
    ) -> MapRegion {
        let id = incident.ulid();
        {
            let mut current = self.current.lock().expect("map job lock");
            if let Some((of, state)) = current.as_ref()
                && state.state == MapRegionState::Running
            {
                let same = *of == id;
                drop(current);
                let mut state = self.state(incident);
                if !same {
                    state.state = MapRegionState::Failed;
                    state.error = Some("another map region is being cut".into());
                }
                return state;
            }
            let failed = |error: &str| MapRegion {
                state: MapRegionState::Failed,
                error: Some(error.into()),
                ..MapRegion::default()
            };
            if !RADIUS_M.contains(&area.radius_m)
                || !(-850_000_000..=850_000_000).contains(&area.lat_e7)
                || !(-1_800_000_000..=1_800_000_000).contains(&area.lon_e7)
            {
                *current = Some((id, failed("centre or radius out of range")));
                drop(current);
                return self.state(incident);
            }
            let Ok(area_id) = Ulid::from_parts(now_ms, u128::from_be_bytes(random16())) else {
                *current = Some((id, failed("the clock is out of range")));
                drop(current);
                return self.state(incident);
            };
            *current = Some((
                id,
                MapRegion {
                    state: MapRegionState::Running,
                    area: Some(area),
                    done: Some(0),
                    total: Some(0),
                    ..MapRegion::default()
                },
            ));
            self.done.store(0, Ordering::Relaxed);
            let label = label
                .map(|l| l.trim().chars().take(MAX_LABEL).collect::<String>())
                .filter(|l| !l.is_empty());
            let job = self.clone();
            tokio::spawn(async move {
                let file = job.area_file(id, area_id);
                let result = async {
                    job.cut(&file, area).await?;
                    let remembered = Remembered {
                        area,
                        label,
                        at: now_ms,
                    };
                    std::fs::write(
                        Self::sidecar(&file),
                        serde_json::to_vec(&remembered).map_err(|e| e.to_string())?,
                    )
                    .map_err(|e| e.to_string())?;
                    tracing::info!(file = %file.display(), "map area cut");
                    let _writing = job.writing.lock().await;
                    job.write_union(id).await
                }
                .await;
                let state = match result {
                    Ok(()) => MapRegion::default(),
                    Err(error) => {
                        tracing::warn!(%error, "cutting the map area failed");
                        failed(&error)
                    }
                };
                *job.current.lock().expect("map job lock") = Some((id, state));
            });
        }
        self.state(incident)
    }

    // [impl->dsn~map-region~3]
    /// Removes one area of `incident` and writes the union of the others; returns the
    /// incident's state. An unknown area changes nothing.
    pub async fn remove(&self, incident: &IncidentId, area: &str) -> MapRegion {
        let id = incident.ulid();
        let Ok(area) = area.parse::<Ulid>() else {
            return self.state(incident);
        };
        let file = self.area_file(id, area);
        let result = {
            let _writing = self.writing.lock().await;
            if file.exists() {
                let _ = std::fs::remove_file(Self::sidecar(&file));
                let _ = std::fs::remove_file(&file);
                tracing::info!(file = %file.display(), "map area removed");
                self.write_union(id).await
            } else {
                Ok(())
            }
        };
        if let Err(error) = result {
            tracing::warn!(%error, "writing the map region failed");
        }
        // A failed cut is no longer the news.
        let mut current = self.current.lock().expect("map job lock");
        if current
            .as_ref()
            .is_some_and(|(of, s)| *of == id && s.state == MapRegionState::Failed)
        {
            *current = None;
        }
        drop(current);
        self.state(incident)
    }

    // [impl->dsn~map-region~3]
    /// Writes the union of an incident's areas: each tile once, from the newest area that
    /// has it. Without areas, the union and the empty directory go. The caller holds
    /// `writing`.
    async fn write_union(&self, incident: Ulid) -> Result<(), String> {
        let file = self.file(incident);
        let areas = self.areas(incident);
        if areas.is_empty() {
            let _ = std::fs::remove_file(&file);
            let _ = std::fs::remove_dir(self.area_dir(incident));
            return Ok(());
        }
        let mut readers = Vec::with_capacity(areas.len());
        for (area, _, _) in &areas {
            let path = self.area_file(incident, *area);
            readers.push(
                AsyncPmTilesReader::new_with_path_and_cache(&path, HashMapCache::default())
                    .await
                    .map_err(|e| format!("{}: {e}", path.display()))?,
            );
        }
        let (tile_type, tile_compression, metadata) = {
            let h = readers[0].get_header();
            (
                h.tile_type,
                h.tile_compression,
                readers[0].get_metadata().await.map_err(|e| e.to_string())?,
            )
        };
        let (mut min_zoom, mut max_zoom) = (u8::MAX, 0);
        let mut chosen: BTreeMap<u64, (TileCoord, usize)> = BTreeMap::new();
        for (i, ((_, remembered, _), reader)) in areas.iter().zip(&readers).enumerate() {
            let h = reader.get_header();
            if h.tile_type != tile_type || h.tile_compression != tile_compression {
                return Err("the areas come from world maps of different formats".into());
            }
            min_zoom = min_zoom.min(h.min_zoom);
            max_zoom = max_zoom.max(h.max_zoom);
            for coord in tiles(remembered.area, h.min_zoom, h.max_zoom) {
                chosen
                    .entry(TileId::from(coord).value())
                    .or_insert((coord, i));
            }
        }
        let (mut west, mut south, mut east, mut north) = bounds(areas[0].1.area);
        for (_, remembered, _) in &areas[1..] {
            let (w, s, e, n) = bounds(remembered.area);
            (west, south, east, north) = (west.min(w), south.min(s), east.max(e), north.max(n));
        }
        let newest = areas[0].1.area;
        let partial = file.with_extension("partial");
        let output = std::fs::File::create(&partial).map_err(|e| e.to_string())?;
        let mut writer = writer(tile_type, tile_compression, min_zoom, max_zoom, metadata)
            .bounds(west, south, east, north)
            .center(
                f64::from(newest.lon_e7) / 1e7,
                f64::from(newest.lat_e7) / 1e7,
            )
            .create(std::io::BufWriter::new(output))
            .map_err(|e| e.to_string())?;
        for (coord, i) in chosen.into_values() {
            if let Some(tile) = readers[i]
                .get_tile(coord)
                .await
                .map_err(|e| e.to_string())?
            {
                writer.add_tile(coord, &tile).map_err(|e| e.to_string())?;
            }
        }
        writer.finalize().map_err(|e| e.to_string())?;
        std::fs::rename(&partial, &file).map_err(|e| e.to_string())?;
        tracing::info!(file = %file.display(), areas = areas.len(), "map region written");
        Ok(())
    }

    // [impl->dsn~map-region~3]
    /// Issues a ticket to read an incident's region; the caller has checked that the user
    /// may read the incident.
    pub fn issue_ticket(&self, incident: &IncidentId) -> String {
        let mut token = [0u8; 32];
        getrandom::fill(&mut token).expect("the operating system provides randomness");
        let token = crate::blobs::hex(&token);
        let now = Instant::now();
        let mut tickets = self.tickets.lock().expect("ticket lock");
        tickets.retain(|_, (_, expires)| *expires > now);
        if tickets.len() >= MAX_TICKETS
            && let Some(oldest) = tickets
                .iter()
                .min_by_key(|(_, (_, expires))| *expires)
                .map(|(k, _)| k.clone())
        {
            tickets.remove(&oldest);
        }
        tickets.insert(token.clone(), (incident.ulid(), now + TICKET_TTL));
        token
    }

    /// Whether `token` is a valid ticket for the region of `incident`.
    fn ticket_allows(&self, token: &str, incident: Ulid) -> bool {
        self.tickets
            .lock()
            .expect("ticket lock")
            .get(token)
            .is_some_and(|(of, expires)| *of == incident && *expires > Instant::now())
    }

    /// The source: as configured, else the Protomaps build of the day before.
    fn source(&self) -> String {
        self.source.clone().unwrap_or_else(|| {
            let day = time::OffsetDateTime::now_utc() - time::Duration::days(1);
            format!(
                "https://build.protomaps.com/{:04}{:02}{:02}.pmtiles",
                day.year(),
                u8::from(day.month()),
                day.day()
            )
        })
    }

    async fn cut(self: &Arc<Self>, file: &Path, area: MapRegionRequest) -> Result<(), String> {
        let source = self.source();
        if source.starts_with("http://") || source.starts_with("https://") {
            let client = crate::http_client()
                .user_agent(concat!("ORDO/", env!("CARGO_PKG_VERSION")))
                .build()
                .map_err(|e| e.to_string())?;
            let reader = AsyncPmTilesReader::new_with_url_and_cache(
                client,
                &source,
                HashMapCache::default(),
            )
            .await
            .map_err(|e| format!("{source}: {e}"))?;
            self.cut_from(reader, file, area).await
        } else {
            let reader =
                AsyncPmTilesReader::new_with_path_and_cache(&source, HashMapCache::default())
                    .await
                    .map_err(|e| format!("{source}: {e}"))?;
            self.cut_from(reader, file, area).await
        }
    }

    async fn cut_from<B: AsyncBackend + Send + Sync + 'static>(
        self: &Arc<Self>,
        reader: AsyncPmTilesReader<B, HashMapCache>,
        file: &Path,
        area: MapRegionRequest,
    ) -> Result<(), String> {
        let (tile_type, tile_compression, min_zoom, max_zoom) = {
            let h = reader.get_header();
            (h.tile_type, h.tile_compression, h.min_zoom, h.max_zoom)
        };
        let metadata = reader.get_metadata().await.map_err(|e| e.to_string())?;
        let coords = tiles(area, min_zoom, max_zoom);
        if let Ok(mut current) = self.current.lock()
            && let Some((_, state)) = current.as_mut()
        {
            state.total = Some(coords.len() as u64);
        }
        let reader = Arc::new(reader);
        let limit = Arc::new(tokio::sync::Semaphore::new(PARALLEL));
        let mut tasks = tokio::task::JoinSet::new();
        for coord in coords {
            let (reader, limit, job) = (reader.clone(), limit.clone(), self.clone());
            tasks.spawn(async move {
                let _permit = limit.acquire().await;
                let tile = reader.get_tile(coord).await;
                job.done.fetch_add(1, Ordering::Relaxed);
                tile.map(|t| (coord, t))
            });
        }
        let mut found = Vec::new();
        while let Some(result) = tasks.join_next().await {
            let (coord, tile) = result
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())?;
            if let Some(tile) = tile {
                found.push((TileId::from(coord).value(), coord, tile));
            }
        }
        found.sort_by_key(|(id, _, _)| *id);

        // Written next to the area, then moved over it: nobody reads half a file.
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let partial = file.with_extension("partial");
        let output = std::fs::File::create(&partial).map_err(|e| e.to_string())?;
        let (min_lon, min_lat, max_lon, max_lat) = bounds(area);
        let mut writer = writer(tile_type, tile_compression, min_zoom, max_zoom, metadata)
            .bounds(min_lon, min_lat, max_lon, max_lat)
            .center(f64::from(area.lon_e7) / 1e7, f64::from(area.lat_e7) / 1e7)
            .create(std::io::BufWriter::new(output))
            .map_err(|e| e.to_string())?;
        for (_, coord, tile) in &found {
            writer.add_tile(*coord, tile).map_err(|e| e.to_string())?;
        }
        writer.finalize().map_err(|e| e.to_string())?;
        std::fs::rename(&partial, file).map_err(|e| e.to_string())?;
        Ok(())
    }
}

// [impl->dsn~map-region~3]
/// `GET /tiles/<incident ULID>.pmtiles`: an incident's region, with range requests, for a
/// valid ticket (header `Authorization: Bearer <ticket>`). Not found while the incident has
/// no area.
pub async fn serve(
    State(app): State<Arc<App>>,
    UrlPath(name): UrlPath<String>,
    request: Request,
) -> Response {
    let Some(incident) = name
        .strip_suffix(".pmtiles")
        .and_then(|id| id.parse::<Ulid>().ok())
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let allowed = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .is_some_and(|token| app.map.ticket_allows(token, incident));
    if !allowed {
        return StatusCode::FORBIDDEN.into_response();
    }
    let file = app.map.file(incident);
    let Ok(meta) = std::fs::metadata(&file) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // Each new union is a new file: its time and size tell it from the one before, so
    // PMTiles notices the change and a device replaces its copy (ADR-0121).
    let tag = format!(
        "\"{:x}-{:x}\"",
        meta.modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos()),
        meta.len()
    );
    match tower_http::services::ServeFile::new(file)
        .try_call(request)
        .await
    {
        Ok(response) => {
            let mut response = response.map(axum::body::Body::new).into_response();
            let headers = response.headers_mut();
            // Never kept by the browser: parts of two versions must not meet. The device's
            // offline copy lives apart, in Cache Storage.
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            if let Ok(tag) = HeaderValue::from_str(&tag) {
                headers.insert(header::ETAG, tag);
            }
            response
        }
        Err(error) => {
            tracing::warn!(%error, "reading a map region failed");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
    }
}

/// A writer for a region or an area: the source's tiles as they are, compressed or not.
fn writer(
    tile_type: pmtiles::TileType,
    compression: Compression,
    min_zoom: u8,
    max_zoom: u8,
    metadata: String,
) -> PmTilesWriter {
    PmTilesWriter::new(tile_type)
        .precompressed(if compression == Compression::Unknown {
            Compression::None
        } else {
            compression
        })
        .min_zoom(min_zoom)
        .max_zoom(max_zoom)
        .center_zoom(max_zoom.min(13))
        .metadata(metadata)
}

/// When a file was last written, ms since the Unix epoch.
fn modified_ms(meta: &std::fs::Metadata) -> Option<u64> {
    let since = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

/// 16 random bytes from the operating system.
fn random16() -> [u8; 16] {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("the operating system provides randomness");
    bytes
}

/// The square around the circle: west, south, east, north in degrees.
fn bounds(area: MapRegionRequest) -> (f64, f64, f64, f64) {
    let (lat, lon) = (f64::from(area.lat_e7) / 1e7, f64::from(area.lon_e7) / 1e7);
    let r = f64::from(area.radius_m);
    let dlat = r / M_PER_DEGREE;
    let dlon = r / (M_PER_DEGREE * lat.to_radians().cos().max(0.01));
    (
        (lon - dlon).max(-180.0),
        (lat - dlat).max(-85.051_128),
        (lon + dlon).min(180.0),
        (lat + dlat).min(85.051_128),
    )
}

/// Web Mercator tile of a point at zoom `z`.
fn tile_of(lon: f64, lat: f64, z: u8) -> (u32, u32) {
    let n = f64::from(1u32 << z);
    let x = ((lon + 180.0) / 360.0 * n).floor();
    let lat = lat.to_radians();
    let y = ((1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0 * n).floor();
    let clamp = |v: f64| v.clamp(0.0, n - 1.0) as u32;
    (clamp(x), clamp(y))
}

/// Every tile from `min_zoom` to `max_zoom` that touches the square around the circle.
fn tiles(area: MapRegionRequest, min_zoom: u8, max_zoom: u8) -> Vec<TileCoord> {
    let (west, south, east, north) = bounds(area);
    (min_zoom..=max_zoom)
        .flat_map(|z| {
            let (x0, y0) = tile_of(west, north, z);
            let (x1, y1) = tile_of(east, south, z);
            (x0..=x1).flat_map(move |x| (y0..=y1).filter_map(move |y| TileCoord::new(z, x, y).ok()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(lat: f64, lon: f64, radius_m: u32) -> MapRegionRequest {
        MapRegionRequest {
            lat_e7: (lat * 1e7) as i32,
            lon_e7: (lon * 1e7) as i32,
            radius_m,
        }
    }

    // [utest->dsn~map-region~3]
    #[test]
    fn the_tiles_cover_the_circle_at_every_zoom() {
        // Augsburg, 10 km.
        let a = area(48.37, 10.9, 10_000);
        let (w, s, e, n) = bounds(a);
        assert!((n - s - 2.0 * 10_000.0 / M_PER_DEGREE).abs() < 1e-9);
        assert!(e - w > n - s, "a degree of longitude is shorter here");
        let tiles = tiles(a, 0, 15);
        assert_eq!(tiles.iter().filter(|t| t.z() == 0).count(), 1);
        let z15: Vec<_> = tiles.iter().filter(|t| t.z() == 15).collect();
        // About 20 km × 20 km of tiles of roughly 0.8 km: some hundreds, not thousands.
        assert!((400..=900).contains(&z15.len()), "{}", z15.len());
        // The centre's tile is among them.
        let (x, y) = tile_of(10.9, 48.37, 15);
        assert!(z15.iter().any(|t| t.x() == x && t.y() == y));
        // Each zoom level once per tile, no duplicates.
        let mut ids: Vec<u64> = tiles.iter().map(|t| TileId::from(*t).value()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), tiles.len());
    }

    fn incident(n: u64) -> IncidentId {
        let server: ordo_core::ServerName = "ordo.example.org".parse().unwrap();
        IncidentId::new(Ulid::from_parts(n, u128::from(n)).unwrap(), &server)
    }

    /// Writes an area as the server keeps it: its file and what it remembers.
    fn put_area(job: &MapJob, incident: &IncidentId, n: u64, label: Option<&str>) -> Ulid {
        let id = Ulid::from_parts(n, u128::from(n)).unwrap();
        let file = job.area_file(incident.ulid(), id);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"PMTiles\x03").unwrap();
        let remembered = Remembered {
            area: area(48.37, 10.9, 1_000),
            label: label.map(str::to_owned),
            at: n,
        };
        std::fs::write(
            MapJob::sidecar(&file),
            serde_json::to_vec(&remembered).unwrap(),
        )
        .unwrap();
        id
    }

    // [utest->dsn~map-region~3]
    #[tokio::test]
    async fn each_incident_lists_its_areas_and_one_is_cut_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let job = Arc::new(MapJob::new(dir.path().to_owned(), None));
        let (a, b) = (incident(1), incident(2));
        assert_eq!(
            job.file(a.ulid()),
            dir.path().join(format!("{}.pmtiles", a.ulid())),
            "one region file per incident, named by its ULID"
        );
        let older = put_area(&job, &a, 10, Some("Rathausplatz"));
        let newer = put_area(&job, &a, 20, None);
        let ready = job.state(&a);
        assert_eq!(ready.state, MapRegionState::Ready);
        assert_eq!(
            ready
                .areas
                .iter()
                .map(|x| (x.id.clone(), x.label.as_deref(), x.bytes))
                .collect::<Vec<_>>(),
            [
                (newer.to_string(), None, 8),
                (older.to_string(), Some("Rathausplatz"), 8)
            ],
            "newest first, with name and size"
        );
        assert_eq!(
            ready.incident,
            Some(a.clone()),
            "the answer names the incident"
        );
        assert_eq!(
            job.state(&b).state,
            MapRegionState::None,
            "the other has none"
        );

        // A wrong area fails for that incident only; its areas stay.
        let failed = job.start(&a, area(48.37, 10.9, 100), None, 30);
        assert_eq!(failed.state, MapRegionState::Failed);
        assert_eq!(failed.areas.len(), 2, "the areas stay");
        assert_eq!(job.state(&b).state, MapRegionState::None);

        // While one is cut, another incident waits.
        *job.current.lock().unwrap() = Some((
            a.ulid(),
            MapRegion {
                state: MapRegionState::Running,
                ..MapRegion::default()
            },
        ));
        let busy = job.start(&b, area(48.37, 10.9, 1_000), None, 30);
        assert_eq!(busy.state, MapRegionState::Failed);
        assert_eq!(busy.incident, Some(b.clone()));
        let running = job.state(&a);
        assert_eq!(
            (running.state, running.areas.len()),
            (MapRegionState::Running, 2)
        );

        // An unknown area changes nothing; an area of another incident is not found there.
        assert_eq!(job.remove(&a, "not a ULID").await.areas.len(), 2);
        assert_eq!(job.remove(&b, &older.to_string()).await.areas.len(), 0);
        assert_eq!(job.state(&a).areas.len(), 2);
    }

    /// A small "world map": every tile around both areas, from zoom 0 to 14, each saying
    /// which map it comes from and where it is.
    fn world(path: &Path, name: &str, areas: &[MapRegionRequest]) {
        let mut coords: Vec<TileCoord> = areas.iter().flat_map(|a| tiles(*a, 0, 14)).collect();
        coords.sort_by_key(|c| TileId::from(*c).value());
        coords.dedup();
        let file = std::fs::File::create(path).unwrap();
        let mut writer = writer(
            pmtiles::TileType::Mvt,
            Compression::None,
            0,
            14,
            "{}".into(),
        )
        .create(std::io::BufWriter::new(file))
        .unwrap();
        for c in coords {
            let content = format!("{name} {}/{}/{}", c.z(), c.x(), c.y());
            writer.add_tile(c, content.as_bytes()).unwrap();
        }
        writer.finalize().unwrap();
    }

    async fn cut_and_wait(
        job: &Arc<MapJob>,
        incident: &IncidentId,
        area: MapRegionRequest,
        at: u64,
    ) {
        job.start(incident, area, None, at);
        while job.state(incident).state == MapRegionState::Running {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(job.state(incident).state, MapRegionState::Ready);
    }

    async fn tile_in(file: &Path, coord: TileCoord) -> Option<String> {
        let reader = AsyncPmTilesReader::new_with_path(file).await.unwrap();
        let tile = reader.get_tile(coord).await.unwrap()?;
        Some(String::from_utf8(tile.to_vec()).unwrap())
    }

    // [utest->dsn~map-region~3]
    #[tokio::test(flavor = "multi_thread")]
    async fn the_region_is_the_union_of_its_areas_the_newest_tile_first() {
        let dir = tempfile::tempdir().unwrap();
        // Two areas 3 km apart, each 1 km around its centre: at zoom 14 each has tiles of
        // its own, at zoom 0 they share one.
        let (west, east) = (area(48.37, 10.88, 1_000), area(48.37, 10.92, 1_000));
        let (old_world, new_world) = (
            dir.path().join("old.pmtiles"),
            dir.path().join("new.pmtiles"),
        );
        world(&old_world, "old", &[west, east]);
        world(&new_world, "new", &[west, east]);
        let maps = dir.path().join("maps");
        let a = incident(1);
        let region = maps.join(format!("{}.pmtiles", a.ulid()));
        let job = Arc::new(MapJob::new(
            maps.clone(),
            Some(old_world.display().to_string()),
        ));
        cut_and_wait(&job, &a, west, 1).await;
        // The second area from a newer build of the world map.
        let job = Arc::new(MapJob::new(
            maps.clone(),
            Some(new_world.display().to_string()),
        ));
        cut_and_wait(&job, &a, east, 2).await;

        let at = |lon: f64, z: u8| {
            let (x, y) = tile_of(lon, 48.37, z);
            TileCoord::new(z, x, y).unwrap()
        };
        let (only_west, only_east, shared) = (at(10.88, 14), at(10.92, 14), at(10.9, 0));
        assert_ne!(only_west, only_east);
        assert_eq!(
            tile_in(&region, only_west)
                .await
                .as_deref()
                .map(|t| &t[..3]),
            Some("old")
        );
        assert_eq!(
            tile_in(&region, only_east)
                .await
                .as_deref()
                .map(|t| &t[..3]),
            Some("new")
        );
        assert_eq!(
            tile_in(&region, shared).await.as_deref(),
            Some("new 0/0/0"),
            "a shared tile once, from the newest area"
        );
        let header = AsyncPmTilesReader::new_with_path(&region).await.unwrap();
        let h = header.get_header();
        assert!(
            h.min_longitude < 10.88 && h.max_longitude > 10.92,
            "bounds around both"
        );

        // Removing the newer area gives the older one its tiles back.
        let state = job.state(&a);
        let newest = state.areas[0].id.clone();
        let state = job.remove(&a, &newest).await;
        assert_eq!(state.areas.len(), 1);
        assert_eq!(tile_in(&region, shared).await.as_deref(), Some("old 0/0/0"));
        assert_eq!(tile_in(&region, only_east).await, None, "the east is gone");

        // Removing the last removes the region.
        let last = state.areas[0].id.clone();
        let state = job.remove(&a, &last).await;
        assert_eq!(state.state, MapRegionState::None);
        assert!(!region.exists() && !maps.join(a.ulid().to_string()).exists());
    }

    // [utest->dsn~map-region~3]
    #[test]
    fn a_ticket_reads_the_region_of_its_incident_only() {
        let job = MapJob::new(std::env::temp_dir(), None);
        let (a, b) = (incident(1), incident(2));
        let ticket = job.issue_ticket(&a);
        assert_eq!(ticket.len(), 64, "32 random bytes, hex");
        assert!(job.ticket_allows(&ticket, a.ulid()));
        assert!(
            !job.ticket_allows(&ticket, b.ulid()),
            "not for another incident"
        );
        assert!(!job.ticket_allows("guessed", a.ulid()));
        assert_ne!(job.issue_ticket(&a), ticket, "a new one every time");
    }

    /// Cuts 1 km around Augsburg from the real Protomaps build (needs internet; run with
    /// `cargo test -p ordo-server -- --ignored protomaps`).
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "downloads from build.protomaps.com"]
    async fn cuts_a_small_region_from_the_protomaps_build() {
        let dir = std::env::temp_dir().join(format!("ordo-map-{}", std::process::id()));
        let job = Arc::new(MapJob::new(dir.clone(), None));
        let started = std::time::Instant::now();
        let a = incident(1);
        job.start(&a, area(48.37, 10.9, 1_000), None, 0);
        while job.state(&a).state == MapRegionState::Running {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        let state = job.state(&a);
        println!("{state:?} in {:?}", started.elapsed());
        assert_eq!(state.state, MapRegionState::Ready, "{state:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_square_stays_on_the_map() {
        let (w, s, e, n) = bounds(area(85.0, 179.9, 50_000));
        assert!(w >= -180.0 && e <= 180.0 && s >= -85.06 && n <= 85.06);
    }
}
