// ORDO's glue to MapLibre GL JS and PMTiles (ADR-0006, MAP-1, MAP-2).
//
// The Rust app imports this module only when the situation map opens. It loads the
// vendored libraries (map/vendor), shows the incident's map region from the device's
// offline copy or from the server (with a ticket, ADR-0062), and draws ORDO's objects, which the app passes as GeoJSON. Everything
// the map shows is also in the app's accessible list (A11Y-5). Points with a `symbol`
// property show that tactical symbol of the profile (MAP-3), the others a circle.
//
// [impl->dsn~situation-map~5]
// [impl->dsn~tactical-symbols~2]
// [impl->dsn~map-drawing~2]

// One region per incident, named by the incident's ULID; read with a ticket.
const regionPath = (incident) => `/tiles/${incident}.pmtiles`;
const authorised = (ticket) => new Headers({ Authorization: `Bearer ${ticket}` });
const OBJECTS = "ordo-objects";
// The shape being drawn (MAP-4), before it is saved, and the chosen object's mark.
const DRAFT = "ordo-draft";
// ORDO's layers a tap can hit, to choose an object on the editor page.
const HIT_LAYERS = ["ordo-symbols", "ordo-points", "ordo-labels", "ordo-areas", "ordo-lines-solid", "ordo-lines-dashed", "ordo-lines-dotted"];
// How far from a tap an object still counts as hit, in CSS pixels (a finger, a glove).
const HIT_SLOP = 12;
// Line patterns while Terra Draw shows a line being reshaped, in pixels.
const DASH_PIXELS = { dashed: [9, 6], dotted: [2, 5] };
// Terra Draw rejects coordinates with more decimals than this (about 0.1 mm).
const PRECISION = 9;
// Line patterns of drawings (profile map/drawings.toml): categories differ by pattern and
// label, not by colour alone.
const DASHES = { solid: null, dashed: [3, 2], dotted: [0.5, 1.5] };
// Germany, until the incident is placed.
const START = { center: [10.45, 51.16], zoom: 5 };
// Tactical symbols: CSS pixels high on the map, drawn at twice that for sharp screens.
const SYMBOL_HEIGHT = 32;
const SYMBOL_SCALE = 2;

let libs;

function script(src) {
  return new Promise((resolve, reject) => {
    if (document.querySelector(`script[src="${src}"]`)) return resolve();
    const el = document.createElement("script");
    el.src = src;
    el.onload = resolve;
    el.onerror = () => reject(new Error(`cannot load ${src}`));
    document.head.append(el);
  });
}

async function load() {
  if (libs) return libs;
  // MapLibre's styles are imported by app.css into the cascade layer `vendor`.
  const maplibre = await import("/map/vendor/maplibre-gl.mjs");
  await script("/map/vendor/pmtiles.js");
  await script("/map/vendor/basemaps.js");
  const protocol = new globalThis.pmtiles.Protocol();
  maplibre.addProtocol("pmtiles", protocol.tile);
  libs = { maplibre, pmtiles: globalThis.pmtiles, basemaps: globalThis.basemaps, protocol };
  return libs;
}

// The device's copy lives in Cache Storage: private to ORDO's origin like OPFS, and
// writable from the page in every browser (Safari cannot write OPFS files outside workers).
const OFFLINE_CACHE = "ordo-map-region";

// The device's copy and its version: the server's ETag when it was saved (ADR-0121).
async function offlineCopy(incident) {
  if (!incident) return null;
  try {
    const cache = await caches.open(OFFLINE_CACHE);
    const response = await cache.match(regionPath(incident));
    if (!response) return null;
    const version = response.headers.get("ETag") ?? "";
    const blob = await response.blob();
    if (blob.size === 0) return null;
    // Named by its version: a new copy is a new archive for PMTiles and the map.
    return { file: new File([blob], `ordo-${incident}-${hashed(version)}.pmtiles`), version };
  } catch {
    return null;
  }
}

async function dropOffline(incident) {
  try {
    await (await caches.open(OFFLINE_CACHE)).delete(regionPath(incident));
  } catch {
    // nothing kept
  }
}

// A short name for a version.
function hashed(text) {
  let h = 0;
  for (const c of text) h = (Math.imul(h, 31) + c.codePointAt(0)) | 0;
  return (h >>> 0).toString(36);
}

// Whether the server has the incident's region: "yes" with its version, "no" (it has none),
// or "unknown" (offline, no ticket yet, or not allowed).
async function onServer(incident, ticket) {
  if (!incident || !ticket) return { state: "unknown" };
  try {
    const response = await fetch(regionPath(incident), { method: "HEAD", headers: authorised(ticket), cache: "no-store" });
    if (response.ok) return { state: "yes", version: response.headers.get("ETag") ?? "" };
    return { state: response.status === 404 ? "no" : "unknown" };
  } catch {
    return { state: "unknown" }; // offline
  }
}

// Where the incident's map region comes from: the device's copy while it is the server's
// version (or the server cannot be asked), else the server, or nowhere. A copy of a region
// the server no longer has is dropped.
async function region({ pmtiles, protocol }, incident, ticket) {
  const [copy, server] = await Promise.all([offlineCopy(incident), onServer(incident, ticket)]);
  if (server.state === "no") {
    if (copy) await dropOffline(incident);
    return { url: null, from: "none", version: null, server: server.state };
  }
  if (copy && (server.state === "unknown" || server.version === copy.version)) {
    const archive = new pmtiles.PMTiles(new pmtiles.FileSource(copy.file));
    protocol.add(archive);
    return { url: `pmtiles://${copy.file.name}`, from: "device", archive, version: copy.version, server: server.state };
  }
  if (server.state === "yes") {
    const url = `${location.origin}${regionPath(incident)}`;
    const archive = new pmtiles.PMTiles(new pmtiles.FetchSource(url, authorised(ticket)));
    protocol.add(archive);
    return { url: `pmtiles://${url}`, from: "server", archive, version: server.version, server: server.state };
  }
  return { url: null, from: "none", version: null, server: server.state };
}

// The map region as the map's base: its source and Protomaps' layers.
const BASE = "protomaps";
const baseSource = (source) => ({
  type: "vector",
  url: source.url,
  attribution: "© <a href=\"https://openstreetmap.org/copyright\">OpenStreetMap</a> contributors",
});
const baseLayers = (l) => l.basemaps.layers(BASE, l.basemaps.namedFlavor("light"), { lang: "de" });

// Nothing placed yet: the map shows the region, the incident's area, not all Germany.
async function fitRegion(map, archive) {
  try {
    const h = await archive.getHeader();
    map.fitBounds([[h.minLon, h.minLat], [h.maxLon, h.maxLat]], { padding: 24, animate: false });
  } catch {
    // no bounds in the archive: keep the view
  }
}

function token(name) {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

/**
 * Creates the map in `element` with the region of `incident` (its ULID), read from the
 * server with `ticket` if the device has no copy; returns a handle, or throws (e.g. no
 * WebGL). With `cooperative` (the hints shown, by MapLibre's keys), the map moves with two
 * fingers or Ctrl and the wheel, so a page scrolls over it with one finger or the wheel.
 */
export async function create(element, centre, label, incident, ticket, cooperative = null) {
  const l = await load();
  const source = await region(l, incident, ticket);
  // Without a region, a plain background.
  const background = { id: "background", type: "background", paint: { "background-color": token("--ordo-color-surface-sunken") } };
  const style = {
    version: 8,
    glyphs: `${location.origin}/map/glyphs/{fontstack}/{range}.pbf`,
    sources: {},
    layers: [background],
  };
  if (source.url) {
    style.sources[BASE] = baseSource(source);
    style.layers = baseLayers(l);
  }
  const map = new l.maplibre.Map({
    container: element,
    style,
    center: centre ?? START.center,
    zoom: centre ? 15 : START.zoom,
    attributionControl: { compact: false },
    // A map within a page (the overview's tile) moves with two fingers; one scrolls the page.
    cooperativeGestures: Boolean(cooperative),
    ...(cooperative ? { locale: cooperative } : {}),
  });
  map.getCanvas().setAttribute("aria-label", label);
  map.addControl(new l.maplibre.NavigationControl({ showCompass: false }));
  await new Promise((resolve) => map.once("load", resolve));
  if (!centre && source.archive) await fitRegion(map, source.archive);
  const accent = token("--ordo-color-action-primary-background");
  const text = token("--ordo-color-text-primary");
  const halo = token("--ordo-color-surface-default");
  map.addSource(OBJECTS, { type: "geojson", data: { type: "FeatureCollection", features: [] } });
  map.addLayer({ id: "ordo-areas", type: "fill", source: OBJECTS, filter: ["==", ["geometry-type"], "Polygon"], paint: { "fill-color": accent, "fill-opacity": 0.2 } });
  for (const [style, dash] of Object.entries(DASHES)) {
    const paint = { "line-color": accent, "line-width": 3, ...(dash ? { "line-dasharray": dash } : {}) };
    map.addLayer({
      id: `ordo-lines-${style}`,
      type: "line",
      source: OBJECTS,
      filter: ["all", ["!=", ["geometry-type"], "Point"], ["==", ["coalesce", ["get", "line"], "solid"], style]],
      layout: { "line-cap": style === "dotted" ? "round" : "butt" },
      paint,
    });
  }
  const point = ["==", ["geometry-type"], "Point"];
  map.addLayer({ id: "ordo-points", type: "circle", source: OBJECTS, filter: ["all", point, ["!", ["has", "symbol"]]], paint: { "circle-radius": 8, "circle-color": accent, "circle-stroke-width": 2, "circle-stroke-color": halo } });
  // Symbols never hide each other: on scene, every unit counts.
  map.addLayer({
    id: "ordo-symbols",
    type: "symbol",
    source: OBJECTS,
    filter: ["all", point, ["has", "symbol"]],
    layout: { "icon-image": ["get", "symbol"], "icon-allow-overlap": true, "icon-ignore-placement": true },
  });
  map.addLayer({
    id: "ordo-labels",
    type: "symbol",
    source: OBJECTS,
    layout: {
      "text-field": ["get", "label"],
      "text-font": ["Noto Sans Medium"],
      "text-size": 14,
      "text-offset": ["case", ["has", "symbol"], ["literal", [0, SYMBOL_HEIGHT / 2 / 14 + 0.3]], ["literal", [0, 1.2]]],
      "text-anchor": "top",
    },
    paint: { "text-color": text, "text-halo-color": halo, "text-halo-width": 2 },
  });
  map.addSource(DRAFT, { type: "geojson", data: { type: "FeatureCollection", features: [] } });
  map.addLayer({ id: "ordo-draft-line", type: "line", source: DRAFT, filter: ["!=", ["geometry-type"], "Point"], paint: { "line-color": text, "line-width": 2, "line-dasharray": [2, 1] } });
  const corner = ["all", ["==", ["geometry-type"], "Point"], ["!", ["has", "chosen"]]];
  map.addLayer({ id: "ordo-draft-corners", type: "circle", source: DRAFT, filter: corner, paint: { "circle-radius": 5, "circle-color": halo, "circle-stroke-width": 2, "circle-stroke-color": text } });
  // The chosen object: a ring around it, its name says the rest in the tool panel.
  map.addLayer({ id: "ordo-chosen", type: "circle", source: DRAFT, filter: ["has", "chosen"], paint: { "circle-radius": SYMBOL_HEIGHT * 0.75, "circle-opacity": 0, "circle-stroke-width": 3, "circle-stroke-color": text } });
  const handle = {
    map, from: source.from, version: source.version, base: source.url ? style.layers.map((x) => x.id) : [], background,
    centred: Boolean(centre), tap: null, hover: null, pinned: null, draw: null, objects: null, hidden: null,
  };
  // The map follows its element's size, not only the window's: a map made in a hidden tab
  // (Führung & Raum on narrow screens, ADR-0095) gets its size when the tab shows.
  handle.sized = new ResizeObserver(() => map.resize());
  handle.sized.observe(element);
  // [impl->dsn~map-drawing~2]
  // Taps go to the editor page, with the object hit, if any (none while Terra Draw edits).
  map.on("click", (e) => {
    if (!handle.tap || handle.hidden) return;
    const box = [[e.point.x - HIT_SLOP, e.point.y - HIT_SLOP], [e.point.x + HIT_SLOP, e.point.y + HIT_SLOP]];
    const hits = map.queryRenderedFeatures(box, { layers: HIT_LAYERS.filter((id) => map.getLayer(id)) });
    // A symbol under the finger wins over a drawing it lies on.
    const hit = hits.find((f) => f.geometry?.type === "Point") ?? hits[0];
    handle.tap(e.lngLat.lng, e.lngLat.lat, hit?.properties?.object ?? null, hit?.geometry?.type === "Point");
  });
  // [impl->dsn~map-object-cards~4]
  // Pointing at an object with a mouse tells the page which one (MAP-11), so it opens the
  // object's card at it; touch has no pointing, a tap opens the card instead.
  let mouse = false;
  let pointed = null;
  const container = map.getContainer();
  const kind = (e) => {
    mouse = e.pointerType === "mouse";
  };
  container.addEventListener("pointermove", kind, true);
  container.addEventListener("pointerdown", kind, true);
  const pointAt = (object) => {
    if (object === pointed) return;
    pointed = object;
    map.getCanvas().style.cursor = handle.tapCursor || (object && handle.tap ? "pointer" : "");
    handle.hover?.(object);
  };
  map.on("mousemove", (e) => {
    if (!mouse || handle.hidden) return pointAt(null);
    const box = [[e.point.x - HIT_SLOP / 2, e.point.y - HIT_SLOP / 2], [e.point.x + HIT_SLOP / 2, e.point.y + HIT_SLOP / 2]];
    const hits = map.queryRenderedFeatures(box, { layers: HIT_LAYERS.filter((id) => map.getLayer(id)) });
    const hit = hits.find((f) => f.geometry?.type === "Point") ?? hits[0];
    pointAt(hit?.properties?.object ?? null);
  });
  map.on("mouseout", () => pointAt(null));
  return handle;
}

/** Calls `callback(object ID or null)` when a mouse starts or stops pointing at an object;
 *  `null` stops it. */
export function onHover(handle, callback) {
  handle.hover = callback;
}

// [impl->dsn~map-object-cards~4]
/** Keeps `element` (a card inside the map's stage) at the point `lng`, `lat` like a pin:
 *  above it, else below, right or left of it, its arrow pointing at the point. Where it
 *  fits on no side, it takes the larger space above or below and scrolls; only on a map
 *  too small for that does it sit at the bottom of the map (`data-side="sheet"`). It
 *  follows the map while it moves. */
export function pinCard(handle, element, lng, lat) {
  unpinCard(handle);
  const map = handle.map;
  const GAP = SYMBOL_HEIGHT * 0.75 + 12;
  const MARGIN = 8;
  // The least height a squeezed card keeps (CSS px): its title and a line or two.
  const LEAST = 160;
  const place = () => {
    const stage = element.parentElement;
    if (!stage || !element.isConnected) return;
    const frame = map.getContainer().getBoundingClientRect();
    const box = stage.getBoundingClientRect();
    const p = map.project([lng, lat]);
    const x = frame.left - box.left + p.x;
    const y = frame.top - box.top + p.y;
    // Measured at its natural height.
    element.style.maxHeight = "";
    const w = element.offsetWidth;
    const h = element.scrollHeight;
    const bottom = frame.top - box.top + frame.height;
    const space = {
      above: y - GAP - MARGIN,
      below: bottom - y - GAP - MARGIN,
      right: box.width - x - GAP - MARGIN,
      left: x - GAP - MARGIN,
    };
    const fitsAcross = h <= frame.height - 2 * MARGIN;
    let side = ["above", "below"].find((s) => h <= space[s])
      ?? (fitsAcross ? ["right", "left"].find((s) => w <= space[s]) : undefined);
    let height = h;
    if (!side) {
      side = space.above >= space.below ? "above" : "below";
      height = space[side];
      if (height < LEAST) side = "sheet";
    }
    element.dataset.side = side;
    if (side === "sheet") {
      element.style.left = element.style.top = "";
      return;
    }
    if (height < h) element.style.maxHeight = `${height}px`;
    let left;
    let top;
    if (side === "above" || side === "below") {
      left = Math.min(Math.max(x - w / 2, MARGIN), Math.max(MARGIN, box.width - w - MARGIN));
      top = side === "above" ? y - GAP - height : y + GAP;
      element.style.setProperty("--arrow-x", `${Math.min(Math.max(x - left, 16), w - 16)}px`);
    } else {
      left = side === "right" ? x + GAP : x - GAP - w;
      const least = frame.top - box.top + MARGIN;
      top = Math.min(Math.max(y - height / 2, least), Math.max(least, bottom - height - MARGIN));
      element.style.setProperty("--arrow-y", `${Math.min(Math.max(y - top, 16), height - 16)}px`);
    }
    element.style.left = `${left}px`;
    element.style.top = `${top}px`;
  };
  const resized = new ResizeObserver(place);
  resized.observe(element);
  map.on("move", place);
  map.on("resize", place);
  handle.pinned = { place, resized };
  place();
}

/** Stops keeping a card at its point. */
export function unpinCard(handle) {
  if (!handle.pinned) return;
  handle.map.off("move", handle.pinned.place);
  handle.map.off("resize", handle.pinned.place);
  handle.pinned.resized.disconnect();
  handle.pinned = null;
}

/** Shows the shape being drawn (a GeoJSON FeatureCollection as text; empty to clear). */
export function setDraft(handle, geojson) {
  handle.map.getSource(DRAFT)?.setData(JSON.parse(geojson));
}

/** Gives the size an SVG's viewBox implies, at `SYMBOL_HEIGHT` CSS pixels high, so every
 * browser draws it the same (an SVG without width and height has no size of its own). */
function sized(svg, scale) {
  const box = /viewBox="[\d.-]+ [\d.-]+ ([\d.]+) ([\d.]+)"/.exec(svg);
  const [w, h] = box ? [Number(box[1]), Number(box[2])] : [1, 1];
  const height = SYMBOL_HEIGHT * scale;
  const width = Math.round((height * w) / h);
  return svg.replace("<svg ", `<svg width="${width}" height="${height}" `);
}

/** Adds the profile's tactical symbols (a JSON object: symbol ID → SVG text) as images. */
export async function setSymbols(handle, json) {
  const symbols = JSON.parse(json);
  await Promise.all(
    Object.entries(symbols).map(async ([id, svg]) => {
      if (handle.map.hasImage(id)) return;
      const image = new Image();
      image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(sized(svg, SYMBOL_SCALE))}`;
      try {
        await image.decode();
        handle.map.addImage(id, image, { pixelRatio: SYMBOL_SCALE });
      } catch {
        // without this image the object shows as a circle
      }
    }),
  );
  // How many symbols the map has, for support and tests.
  handle.map.getContainer().dataset.symbols = String(Object.keys(symbols).filter((id) => handle.map.hasImage(id)).length);
}

/** Moves the map to the device's position, asked once (browser geolocation), without an
 *  animation, so objects are placed there right away; fails with "denied" or "unavailable". */
export function locate(handle) {
  return new Promise((resolve, reject) => {
    if (!navigator.geolocation) return reject("unavailable");
    navigator.geolocation.getCurrentPosition(
      (p) => {
        const at = [p.coords.longitude, p.coords.latitude];
        handle.map.jumpTo({ center: at, zoom: Math.max(handle.map.getZoom(), 16) });
        resolve(at);
      },
      (e) => reject(e.code === e.PERMISSION_DENIED ? "denied" : "unavailable"),
      { enableHighAccuracy: true, timeout: 20000, maximumAge: 60000 },
    );
  });
}

const ME = "ordo-me";

// [impl->dsn~crew-workspace~4]
/** Shows the device's position as a dot named `label` and keeps it current (browser
 *  geolocation; the position stays on the device). The first fix fits the map to the
 *  position and the point `lng`, `lat` (the Auftrag's pin), so both are in view. Resolves
 *  with the first fix; fails with "denied" or "unavailable". */
export function followMe(handle, lng, lat, label) {
  stopFollowingMe(handle);
  const map = handle.map;
  if (!map.getSource(ME)) {
    const accent = token("--ordo-color-action-primary-background");
    const text = token("--ordo-color-text-primary");
    const halo = token("--ordo-color-surface-default");
    map.addSource(ME, { type: "geojson", data: { type: "FeatureCollection", features: [] } });
    map.addLayer({ id: "ordo-me", type: "circle", source: ME, paint: { "circle-radius": 9, "circle-color": accent, "circle-stroke-width": 4, "circle-stroke-color": halo } });
    map.addLayer({
      id: "ordo-me-label",
      type: "symbol",
      source: ME,
      layout: { "text-field": ["get", "label"], "text-font": ["Noto Sans Medium"], "text-size": 14, "text-offset": [0, 1.2], "text-anchor": "top" },
      paint: { "text-color": text, "text-halo-color": halo, "text-halo-width": 2 },
    });
  }
  return new Promise((resolve, reject) => {
    if (!navigator.geolocation) return reject("unavailable");
    let first = true;
    handle.me = navigator.geolocation.watchPosition(
      (p) => {
        const at = [p.coords.longitude, p.coords.latitude];
        map.getSource(ME)?.setData({ type: "FeatureCollection", features: [{ type: "Feature", properties: { label }, geometry: { type: "Point", coordinates: at } }] });
        if (first) {
          first = false;
          const bounds = new libs.maplibre.LngLatBounds(at, at).extend([lng, lat]);
          map.fitBounds(bounds, { padding: 48, maxZoom: 17, animate: false });
          resolve(at);
        }
      },
      (e) => {
        stopFollowingMe(handle);
        reject(e.code === e.PERMISSION_DENIED ? "denied" : "unavailable");
      },
      { enableHighAccuracy: true, timeout: 20000, maximumAge: 10000 },
    );
  });
}

/** Stops showing the device's position. */
export function stopFollowingMe(handle) {
  if (handle.me != null) navigator.geolocation?.clearWatch(handle.me);
  handle.me = null;
  handle.map.getSource(ME)?.setData({ type: "FeatureCollection", features: [] });
}

/** Shows ORDO's objects (a GeoJSON FeatureCollection as text), except the one being
 *  reshaped, which Terra Draw shows meanwhile. */
export function setObjects(handle, geojson) {
  handle.objects = JSON.parse(geojson);
  showObjects(handle);
}

function showObjects(handle) {
  if (!handle.objects) return;
  const features = handle.objects.features.filter((f) => f.properties?.object !== handle.hidden);
  handle.map.getSource(OBJECTS)?.setData({ ...handle.objects, features });
}

/** The mouse pointer over the map while a click places or draws (MAP-4): "crosshair";
 *  null for the usual one (a hand to move the map, a pointer on objects). */
export function setTapCursor(handle, cursor) {
  handle.tapCursor = cursor || "";
  handle.map.getCanvas().style.cursor = handle.tapCursor;
}

/** Calls `callback(longitude, latitude, object ID or null, whether the object is a symbol)`
 *  for each tap on the map; `null` stops it. */
export function onTap(handle, callback) {
  handle.tap = callback;
}

/** Removes the map and everything it holds. */
export function destroy(handle) {
  handle.removed = true;
  unpinCard(handle);
  handle.sized?.disconnect();
  if (handle.me != null) navigator.geolocation?.clearWatch(handle.me);
  try {
    handle.draw?.stop();
  } catch {
    // already stopped
  }
  handle.map.remove();
}

async function terraDraw(handle) {
  if (handle.draw) return handle.draw;
  await script("/map/vendor/terra-draw.js");
  await script("/map/vendor/terra-draw-maplibre-gl-adapter.js");
  const td = globalThis.terraDraw;
  const accent = token("--ordo-color-action-primary-background");
  const text = token("--ordo-color-text-primary");
  const halo = token("--ordo-color-surface-default");
  const editable = { draggable: true, coordinates: { draggable: true, midpoints: true, deletable: false } };
  const draw = new td.TerraDraw({
    adapter: new globalThis.terraDrawMaplibreGlAdapter.TerraDrawMapLibreGLAdapter({ map: handle.map, coordinatePrecision: PRECISION }),
    // ORDO's object IDs, not Terra Draw's UUIDs.
    idStrategy: { isValidId: (id) => typeof id === "string" && id.length > 0, getId: () => crypto.randomUUID() },
    modes: [
      new td.TerraDrawPolygonMode({ editable: false, styles: { fillColor: accent, fillOpacity: 0.2, outlineColor: text, outlineWidth: 2 } }),
      new td.TerraDrawLineStringMode({ editable: false, styles: { lineStringColor: text, lineStringWidth: 3 } }),
      new td.TerraDrawSelectMode({
        // The shape stays chosen until the editor page saves or discards it.
        allowManualDeselection: false,
        keyEvents: { deselect: null, delete: null, rotate: null, scale: null },
        flags: { polygon: { feature: editable }, linestring: { feature: editable } },
        styles: {
          selectedPolygonColor: accent,
          selectedPolygonFillOpacity: 0.3,
          selectedPolygonOutlineColor: text,
          selectedPolygonOutlineWidth: 3,
          selectedLineStringColor: text,
          selectedLineStringWidth: 4,
          selectedLineStringDash: (f) => DASH_PIXELS[f.properties?.line] ?? undefined,
          // Corners: large enough for a finger; the middle of each side, to add one.
          selectionPointWidth: 9,
          selectionPointColor: halo,
          selectionPointOutlineColor: text,
          selectionPointOutlineWidth: 3,
          midPointWidth: 6,
          midPointColor: accent,
          midPointOutlineColor: halo,
          midPointOutlineWidth: 2,
        },
      }),
    ],
  });
  // Terra Draw starts in its own mode "static", where it only shows its shapes.
  draw.start();
  handle.draw = draw;
  return draw;
}

const rounded = (geometry) => {
  const round = ([lon, lat]) => [Number(lon.toFixed(PRECISION)), Number(lat.toFixed(PRECISION))];
  if (geometry.type === "LineString") return { ...geometry, coordinates: geometry.coordinates.map(round) };
  return { ...geometry, coordinates: geometry.coordinates.map((ring) => ring.map(round)) };
};

/** Lets the pointer reshape a drawing (`object`, its GeoJSON `geometry` as text, its line
 *  pattern): corners dragged, corners added from the middle of a side, the shape moved. */
export async function reshape(handle, object, geometry, line) {
  const draw = await terraDraw(handle);
  draw.clear();
  const g = rounded(JSON.parse(geometry));
  const mode = g.type === "Polygon" ? "polygon" : "linestring";
  const [checked] = draw.addFeatures([{ id: object, type: "Feature", geometry: g, properties: { mode, line } }]);
  if (!checked?.valid) throw new Error(checked?.reason ?? "invalid shape");
  draw.setMode("select");
  draw.selectFeature(object);
  handle.hidden = object;
  showObjects(handle);
}

/** The shape being reshaped, as GeoJSON text, or null. */
export function reshaped(handle) {
  if (!handle.draw || !handle.hidden) return null;
  const feature = handle.draw.getSnapshotFeature(handle.hidden);
  return feature ? JSON.stringify(feature.geometry) : null;
}

/** Ends reshaping; the map shows the object as saved again. */
export function stopReshaping(handle) {
  if (handle.draw) {
    handle.draw.setMode("static");
    handle.draw.clear();
  }
  handle.hidden = null;
  showObjects(handle);
}

/** The centre of the map: [longitude, latitude]. */
export function centre(handle) {
  const c = handle.map.getCenter();
  return [c.lng, c.lat];
}

/** Moves the map to a point; its size first, as it may have been in a hidden tab. */
export function flyTo(handle, lng, lat) {
  handle.map.resize();
  handle.map.flyTo({ center: [lng, lat], zoom: Math.max(handle.map.getZoom(), 15) });
}

/**
 * Gives the map the incident's region as it is now (MAP-8, ADR-0121): once the server has
 * it or the ticket to read it came, under ORDO's layers in place of the plain background;
 * a new version, or the device's copy of it, in place of the old; none once the server has
 * none. Returns where the region comes from now: "device", "server" or "none".
 */
export async function useRegion(handle, incident, ticket) {
  if (handle.looking) return handle.from;
  handle.looking = true;
  try {
    const l = await load();
    const source = await region(l, incident, ticket);
    const { map } = handle;
    // Gone meanwhile, or nothing new.
    if (handle.removed || (source.from === handle.from && source.version === handle.version)) return handle.from;
    // Without the server to ask, keep what the map shows.
    if (source.server === "unknown" && handle.from !== "none") return handle.from;
    const first = map.getStyle().layers.find((x) => !handle.base.includes(x.id) && x.id !== "background")?.id;
    for (const id of handle.base) if (map.getLayer(id)) map.removeLayer(id);
    if (map.getSource(BASE)) map.removeSource(BASE);
    handle.base = [];
    const was = handle.from;
    handle.from = source.from;
    handle.version = source.version;
    if (!source.url) {
      if (!map.getLayer("background")) map.addLayer(handle.background, first);
      return handle.from;
    }
    map.addSource(BASE, baseSource(source));
    if (map.getLayer("background")) map.removeLayer("background");
    const layers = baseLayers(l);
    for (const layer of layers) map.addLayer(layer, first);
    handle.base = layers.map((x) => x.id);
    if (was === "none" && !handle.centred && !handle.objects?.features?.length) await fitRegion(map, source.archive);
    return handle.from;
  } finally {
    handle.looking = false;
  }
}

/** Where the map region comes from: "device", "server" or "none". */
export function regionSource(handle) {
  return handle.from;
}

/**
 * Whether the server has the incident's region, the size of the device's copy (0: none),
 * and whether that copy is the server's version.
 */
export async function offlineState(incident, ticket) {
  const [copy, server] = await Promise.all([offlineCopy(incident), onServer(incident, ticket)]);
  if (server.state === "no" && copy) await dropOffline(incident);
  return {
    server: server.state === "yes",
    device: copy && server.state !== "no" ? copy.file.size : 0,
    current: Boolean(copy) && (server.state !== "yes" || server.version === copy.version),
  };
}

/** Keeps the incident's whole map region on the device (Cache Storage), one per incident. */
export async function saveOffline(incident, ticket) {
  // A few hundred MB the device must not drop when space runs low: ask for persistent
  // storage. Not awaited: a browser may ask the person and wait for the answer, and nothing
  // breaks if it says no.
  navigator.storage?.persist?.().catch(() => false);
  const response = await fetch(regionPath(incident), { headers: authorised(ticket), cache: "no-store" });
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  const cache = await caches.open(OFFLINE_CACHE);
  await cache.put(regionPath(incident), response);
  const copy = await offlineCopy(incident);
  return copy ? copy.file.size : 0;
}

