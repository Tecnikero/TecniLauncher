//! Control de congestión del túnel de mundos.
//!
//! El de fábrica (Cubic) toma cada paquete perdido como un atasco y frena un 30 %. En WiFi se
//! pierden paquetes sueltos sin que haya atasco: con un 1 % la velocidad se desploma, el mundo se
//! acumula en la cola y el juego va segundos por detrás. Aquí Cubic sigue mandando, pero:
//! - una pérdida suelta, sin que suba el ping ni se pierda mucho, no frena;
//! - si el ping sube (la cola del router se llena), frena **antes** de que se pierdan paquetes;
//! - si se pierde mucho, frena como siempre.

use std::any::Any;
use std::sync::Arc;
use std::time::{Duration, Instant};

use noq_proto::congestion::{Controller, ControllerFactory, ControllerMetrics, CubicConfig};
use noq_proto::RttEstimator;

/// Datos en vuelo que se permiten siempre que no se pierda mucho: evita que otra descarga de la
/// casa, que también llena la cola, deje sin sitio al juego.
const FLOOR: u64 = 32 * 1024;
/// Subida del ping que ya es cola: desde aquí las pérdidas cuentan como atasco.
const QUEUE_LOSS: Duration = Duration::from_millis(30);
/// Subida del ping que hace frenar aunque no se pierda nada.
const QUEUE_CUT: Duration = Duration::from_millis(60);
/// Pérdidas (en %) que siempre son un atasco, y cuántos paquetes se miran.
const HEAVY_LOSS: u32 = 10;
const LOSS_SAMPLE: u32 = 100;
/// El ping mínimo se renueva: la ruta puede cambiar.
const MIN_RTT_AGE: Duration = Duration::from_secs(30);

#[derive(Debug, Default)]
pub struct WorldControl(Arc<CubicConfig>);

impl ControllerFactory for WorldControl {
    fn build(self: Arc<Self>, now: Instant, mtu: u16) -> Box<dyn Controller> {
        Box::new(World {
            cubic: self.0.clone().build(now, mtu),
            now_min: Duration::MAX,
            old_min: Duration::MAX,
            min_since: now,
            srtt: Duration::ZERO,
            acked: 0,
            lost: 0,
            heavy: false,
            last_cut: None,
        })
    }
}

struct World {
    cubic: Box<dyn Controller>,
    /// Ping mínimo del periodo actual y del anterior.
    now_min: Duration,
    old_min: Duration,
    min_since: Instant,
    srtt: Duration,
    /// Paquetes de la muestra en curso.
    acked: u32,
    lost: u32,
    /// La última muestra perdió mucho.
    heavy: bool,
    last_cut: Option<Instant>,
}

impl std::fmt::Debug for World {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("World").field("cubic", &self.cubic).field("srtt", &self.srtt).finish_non_exhaustive()
    }
}

impl World {
    fn min_rtt(&self) -> Duration {
        self.now_min.min(self.old_min)
    }

    /// ¿El ping está por encima del mínimo más de `limit` (o de un cuarto/medio ping si es largo)?
    fn queued(&self, limit: Duration, part: u32) -> bool {
        let min = self.min_rtt();
        min != Duration::MAX && self.srtt.saturating_sub(min) > limit.max(min / part)
    }

    fn sample(&mut self) {
        let total = self.acked + self.lost;
        // Mucha pérdida se ve antes de llenar la muestra.
        if self.lost * 100 > HEAVY_LOSS * LOSS_SAMPLE {
            self.heavy = true;
        }
        if total >= LOSS_SAMPLE {
            self.heavy = self.lost * 100 > HEAVY_LOSS * total;
            (self.acked, self.lost) = (0, 0);
        }
    }
}

impl Controller for World {
    fn on_ack(&mut self, now: Instant, sent: Instant, bytes: u64, pn: u64, app_limited: bool, rtt: &RttEstimator) {
        self.acked += 1;
        self.sample();
        self.srtt = rtt.get();
        if now.saturating_duration_since(self.min_since) > MIN_RTT_AGE {
            self.old_min = self.now_min;
            self.now_min = Duration::MAX;
            self.min_since = now;
        }
        self.now_min = self.now_min.min(self.srtt);
        // Un frenazo por vuelta: solo cuenta lo enviado después del anterior.
        if self.queued(QUEUE_CUT, 2) && self.window() > FLOOR && self.last_cut.is_none_or(|c| sent > c) {
            self.last_cut = Some(now);
            self.cubic.on_congestion_event(now, now, false, true, 0, pn);
            return;
        }
        self.cubic.on_ack(now, sent, bytes, pn, app_limited, rtt);
    }

    fn on_packet_lost(&mut self, _bytes: u16, _pn: u64, _now: Instant) {
        self.lost += 1;
        self.sample();
    }

    fn on_congestion_event(&mut self, now: Instant, sent: Instant, persistent: bool, ecn: bool, bytes: u64, pn: u64) {
        if persistent || ecn || self.heavy || self.queued(QUEUE_LOSS, 4) {
            self.last_cut = Some(now);
            self.heavy |= persistent;
            self.cubic.on_congestion_event(now, sent, persistent, ecn, bytes, pn);
        }
    }

    fn on_spurious_congestion_event(&mut self) {
        self.cubic.on_spurious_congestion_event();
    }

    fn on_mtu_update(&mut self, new_mtu: u16) {
        self.cubic.on_mtu_update(new_mtu);
    }

    fn window(&self) -> u64 {
        if self.heavy {
            self.cubic.window()
        } else {
            self.cubic.window().max(FLOOR)
        }
    }

    fn metrics(&self) -> ControllerMetrics {
        let mut m = self.cubic.metrics();
        m.congestion_window = self.window();
        m
    }

    fn clone_box(&self) -> Box<dyn Controller> {
        Box::new(World { cubic: self.cubic.clone_box(), ..*self })
    }

    fn initial_window(&self) -> u64 {
        FLOOR
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lose(c: &mut dyn Controller, now: Instant, packets: u32) {
        for pn in 0..packets {
            c.on_packet_lost(1200, u64::from(pn), now);
        }
        c.on_congestion_event(now, now, false, false, 1200 * u64::from(packets), u64::from(packets));
    }

    #[test]
    fn una_perdida_suelta_no_frena_y_muchas_si() {
        let now = Instant::now();
        let mut c = Arc::new(WorldControl::default()).build(now, 1200);
        let start = c.window();
        lose(&mut *c, now, 2);
        assert_eq!(c.window(), start, "WiFi con pérdidas sueltas");
        lose(&mut *c, now, 20);
        assert!(c.window() < start / 2, "atasco de verdad: {}", c.window());
    }

    #[test]
    fn el_atasco_persistente_frena_aunque_se_pierda_poco() {
        let now = Instant::now();
        let mut c = Arc::new(WorldControl::default()).build(now, 1200);
        c.on_congestion_event(now, now, true, false, 1200, 1);
        assert_eq!(c.window(), 2 * 1200);
    }
}
