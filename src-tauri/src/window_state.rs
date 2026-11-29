//! Persistenz der Fenstergeometrie in der bestehenden SQLite-DB (Tabelle `app_settings`,
//! Migration 0005) — statt tauri-plugin-window-state.
//!
//! Begründung der Variante: Das Plugin stellt die gespeicherte Größe ungeprüft wieder her
//! und akzeptiert die Position, sobald sie irgendeinen Monitor auch nur schneidet
//! (`m.intersects(...)` in dessen `restore_state`). Auf einem kleineren Screen bzw. nach
//! Monitor-Wechsel landet das Fenster damit halb außerhalb des sichtbaren Bereichs.
//! Hier wird dagegen nur wiederhergestellt, wenn das gespeicherte Rechteck vollständig in
//! einen aktuellen Monitor passt (siehe `rect_fits_in_monitors`). Die eigene Lösung nutzt
//! die ohnehin vorhandene DB, die Migrations-Infrastruktur und braucht keine neue
//! Abhängigkeit und keine zusätzlichen Capability-Permissions.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tauri::{Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent};

use crate::state::AppState;

/// Schlüssel des Fensterzustands in der app_settings-Tabelle.
pub const WINDOW_STATE_KEY: &str = "window_state";

/// Mindestens so lange warten zwischen zwei DB-Schreibzugriffen während Resize/Move.
const PERSIST_THROTTLE: Duration = Duration::from_millis(500);

/// Gespeicherte Fenstergeometrie in physischen Pixeln (outer size/position).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowGeometry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

/// Rechteck eines Monitors in physischen Pixeln — eigene, unit-testbare Abstraktion über
/// `tauri::Monitor` (dessen Felder privat sind).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl From<&Monitor> for MonitorRect {
    fn from(m: &Monitor) -> Self {
        let pos = m.position();
        let size = m.size();
        Self {
            x: pos.x,
            y: pos.y,
            width: size.width,
            height: size.height,
        }
    }
}

/// true, wenn das Rechteck (x, y, width, height) vollständig in mindestens einem Monitor
/// liegt. i64-Rechnung, damit x + width nicht überläuft. Ein gespeicherter Zustand, der
/// über zwei Monitore gespannt war, gilt damit als „passt nicht“ — dann wird der Default
/// aus tauri.conf.json verwendet (sichere Wahl nach Monitor-Wechsel).
pub fn rect_fits_in_monitors(
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    monitors: &[MonitorRect],
) -> bool {
    if width == 0 || height == 0 {
        return false;
    }
    let (rx, ry, rw, rh) = (x as i64, y as i64, width as i64, height as i64);
    monitors.iter().any(|m| {
        let (mx, my, mw, mh) = (m.x as i64, m.y as i64, m.width as i64, m.height as i64);
        rx >= mx && ry >= my && rx + rw <= mx + mw && ry + rh <= my + mh
    })
}

/// Speichert die Geometrie als JSON in app_settings (UPSERT). Fehler als String, damit
/// Aufrufer sie loggen und auf den Default zurückfallen können.
pub fn save(conn: &Connection, geom: &WindowGeometry) -> Result<(), String> {
    let json = serde_json::to_string(geom).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![WINDOW_STATE_KEY, json],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Lädt die gespeicherte Geometrie; `Ok(None)` wenn noch nichts gespeichert wurde.
/// Kaputtes JSON wird als `Err` gemeldet — der Aufrufer fällt dann auf den Default zurück.
pub fn load(conn: &Connection) -> Result<Option<WindowGeometry>, String> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            params![WINDOW_STATE_KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    match raw {
        None => Ok(None),
        Some(json) => serde_json::from_str(&json).map(Some).map_err(|e| {
            format!("app_settings[{WINDOW_STATE_KEY}] enthält kein gültiges JSON: {e}")
        }),
    }
}

/// Stellt die gespeicherte Geometrie wieder her — nur wenn sie in die aktuellen Screens
/// passt (Monitor-Wechsel, kleinerer Screen). Andernfalls bleibt der Default aus
/// tauri.conf.json (1440x900) wirksam. Ein gespeicherter maximierter Zustand wird immer
/// wiederhergestellt (maximiert passt auf jeden Screen).
pub fn restore(window: &WebviewWindow, conn: &Connection) {
    let geom = match load(conn) {
        Ok(geom) => geom,
        Err(e) => {
            log::warn!("Fensterzustand konnte nicht gelesen werden, Default wird verwendet: {e}");
            None
        }
    };
    let Some(geom) = geom else { return };
    if geom.maximized {
        if let Err(e) = window.maximize() {
            log::warn!("Fenster konnte nicht maximiert werden: {e}");
        }
        return;
    }
    let monitors: Vec<MonitorRect> = window
        .available_monitors()
        .map(|ms| ms.iter().map(MonitorRect::from).collect())
        .unwrap_or_default();
    if !rect_fits_in_monitors(geom.x, geom.y, geom.width, geom.height, &monitors) {
        log::info!(
            "Gespeicherte Fenstergeometrie ({}x{} bei {},{}) passt nicht in die aktuellen Screens — Default aus tauri.conf.json wird verwendet.",
            geom.width,
            geom.height,
            geom.x,
            geom.y
        );
        return;
    }
    // Erst Größe, dann Position setzen: So wird die Position nicht schon beim Vergrößern
    // an den Bildschirmrand clamped.
    if let Err(e) = window.set_size(PhysicalSize::new(geom.width, geom.height)) {
        log::warn!("Fenstergröße konnte nicht wiederhergestellt werden: {e}");
        return;
    }
    if let Err(e) = window.set_position(PhysicalPosition::new(geom.x, geom.y)) {
        log::warn!("Fensterposition konnte nicht wiederhergestellt werden: {e}");
    }
}

/// Throttle-/Cache-Zustand für das Persistieren. Wird als eigener State verwaltet.
pub struct PersistThrottle(pub Mutex<PersistState>);

/// Letzter DB-Schreibzeitpunkt (Throttle) und zuletzt gemeldete Geometrie (Cache für
/// das Flushen beim Schließen — siehe `register_persistence`).
#[derive(Default)]
pub struct PersistState {
    pub last_write: Option<Instant>,
    pub last_geom: Option<WindowGeometry>,
}

/// Registriert den Window-Event-Handler: persistiert die aktuelle Geometrie gedrosselt
/// bei Resize/Move und flusht beim Schließen (`CloseRequested`) die zuletzt gecachte
/// Geometrie in die DB.
///
/// Wichtig: Im `CloseRequested`-Arm dürfen KEINE Window-Getter (`is_maximized`,
/// `outer_position`, `outer_size`) aufgerufen werden. Auf Windows dispatcht tao
/// Window-Events inline aus `wnd_proc` heraus; die Getter laufen als synchrone
/// Request/Reply über `tauri-runtime-wry` zurück in den Event-Loop und locken dabei
/// u. a. taos nicht-reentrantes `window_state`-Mutex — hält der Aufrufer es gerade,
/// deadlockt der Main-Thread mitten im Schließen, das Fenster wird nie zerstört und
/// der Prozess erreicht nie `ExitRequested`/`process::exit` (Windows: Fenster lässt
/// sich nicht schließen). Daher wird beim Schließen nur der Cache geschrieben.
pub fn register_persistence(window: &WebviewWindow) {
    // Ausgangsgeometrie einmalig cachen (hier im setup, nicht im Event-Handler).
    if let Some(geom) = current_geometry(window) {
        let throttle = window.app_handle().state::<PersistThrottle>();
        if let Ok(mut state) = throttle.0.lock() {
            state.last_geom = Some(geom);
        }
    }
    let w = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Resized(_) | WindowEvent::Moved(_) => persist(&w),
        WindowEvent::CloseRequested { .. } => flush_cached(&w),
        _ => {}
    });
}

/// Aktuelle äußere Geometrie des Fensters; `None` wenn sie nicht abfragbar ist.
fn current_geometry(window: &WebviewWindow) -> Option<WindowGeometry> {
    let maximized = window.is_maximized().unwrap_or(false);
    let pos = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    Some(WindowGeometry {
        x: pos.x,
        y: pos.y,
        width: size.width,
        height: size.height,
        maximized,
    })
}

/// Schreibt die aktuelle Geometrie in die DB, sofern der Throttle es zulässt. Der
/// Cache (`last_geom`) wird immer aktualisiert, auch wenn der Schreibzugriff
/// gedrosselt wird.
fn persist(window: &WebviewWindow) {
    let Some(geom) = current_geometry(window) else {
        return;
    };
    let app = window.app_handle();
    let state = app.state::<AppState>();
    let Ok(conn) = state.db.lock() else {
        return;
    };
    let throttle = app.state::<PersistThrottle>();
    let mut st = match throttle.0.lock() {
        Ok(l) => l,
        Err(_) => return,
    };
    st.last_geom = Some(geom);
    let now = Instant::now();
    if st
        .last_write
        .is_some_and(|l| now.duration_since(l) < PERSIST_THROTTLE)
    {
        return;
    }
    match save(&conn, &geom) {
        Ok(()) => st.last_write = Some(now),
        Err(e) => log::warn!("Fenstergeometrie konnte nicht gespeichert werden: {e}"),
    }
}

/// Flusht die zuletzt gecachte Geometrie in die DB (ungedrosselt) — ohne das Fenster
/// abzufragen. Aufruf nur aus `CloseRequested`: Dort ist die Geometrie seit dem
/// letzten Resize/Move nicht mehr änderbar, der Cache also exakt.
fn flush_cached(window: &WebviewWindow) {
    let app = window.app_handle();
    let state = app.state::<AppState>();
    let Ok(conn) = state.db.lock() else {
        return;
    };
    let throttle = app.state::<PersistThrottle>();
    let mut st = match throttle.0.lock() {
        Ok(l) => l,
        Err(_) => return,
    };
    let Some(geom) = st.last_geom else {
        return;
    };
    match save(&conn, &geom) {
        Ok(()) => st.last_write = Some(Instant::now()),
        Err(e) => log::warn!("Fenstergeometrie konnte nicht gespeichert werden: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;
    use crate::migrations::migrations;

    fn monitor(x: i32, y: i32, width: u32, height: u32) -> MonitorRect {
        MonitorRect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn rect_fits_when_fully_inside_one_monitor() {
        let monitors = vec![monitor(0, 0, 1920, 1080), monitor(1920, 0, 1280, 1024)];
        assert!(rect_fits_in_monitors(100, 100, 1440, 900, &monitors));
        assert!(rect_fits_in_monitors(0, 0, 1920, 1080, &monitors));
        // exakt am rechten Rand des zweiten Monitors
        assert!(rect_fits_in_monitors(1920, 0, 1280, 1024, &monitors));
    }

    #[test]
    fn rect_does_not_fit_on_smaller_screen_or_after_monitor_change() {
        let small = vec![monitor(0, 0, 1024, 768)];
        // Default 1440x900 passt nicht auf einen 1024x768-Screen
        assert!(!rect_fits_in_monitors(0, 0, 1440, 900, &small));
        // Monitor weg: gespeicherte Position liegt komplett außerhalb
        let moved = vec![monitor(0, 0, 1920, 1080)];
        assert!(!rect_fits_in_monitors(2560, 0, 1440, 900, &moved));
        // über zwei Monitore gespannt -> gilt als „passt nicht"
        let two = vec![monitor(0, 0, 1920, 1080), monitor(1920, 0, 1920, 1080)];
        assert!(!rect_fits_in_monitors(1600, 100, 1440, 900, &two));
        // negative Koordinaten (Monitor links vom Hauptmonitor) sind erlaubt, wenn enthalten
        let left = vec![monitor(-1920, 0, 1920, 1080), monitor(0, 0, 1920, 1080)];
        assert!(rect_fits_in_monitors(-1920, 0, 1440, 900, &left));
        // hängend über den unteren Rand
        assert!(!rect_fits_in_monitors(0, 500, 1440, 900, &two));
        // degenerierte Größe
        assert!(!rect_fits_in_monitors(0, 0, 0, 900, &two));
        // keine Monitore gemeldet -> sicherheitshalber nicht wiederherstellen
        assert!(!rect_fits_in_monitors(0, 0, 1440, 900, &[]));
    }

    #[test]
    fn save_load_roundtrip() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrations().to_latest(&mut conn).unwrap();
        assert_eq!(load(&conn).unwrap(), None);
        let geom = WindowGeometry {
            x: -100,
            y: 50,
            width: 1440,
            height: 900,
            maximized: false,
        };
        save(&conn, &geom).unwrap();
        assert_eq!(load(&conn).unwrap(), Some(geom));
        // UPSERT: erneutes Speichern überschreibt
        let geom2 = WindowGeometry {
            maximized: true,
            ..geom
        };
        save(&conn, &geom2).unwrap();
        assert_eq!(load(&conn).unwrap(), Some(geom2));
    }

    #[test]
    fn load_reports_corrupt_json_as_error() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrations().to_latest(&mut conn).unwrap();
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, 'kaputt')",
            params![WINDOW_STATE_KEY],
        )
        .unwrap();
        assert!(load(&conn).is_err());
    }
}
