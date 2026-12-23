//! Mesures de fluidité pendant un trajet automatique, et mémoire utilisée.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

/// Heure actuelle en millisecondes. L'interface règle son horloge dessus.
pub fn now_ms() -> f64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH);
    elapsed.unwrap_or_default().as_secs_f64() * 1000.0
}

/// Note chaque image présentée, tant que la mesure est en cours.
#[derive(Debug, Default)]
pub struct Recorder {
    last_frame: Option<Instant>,
    /// Durées en millisecondes.
    intervals: Vec<f64>,
    delays: Vec<f64>,
    work: Vec<f64>,
}

/// Résumé d'une mesure, durées en millisecondes.
/// « Lent » : seul un cas sur cent est plus lent encore.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub frames: usize,
    pub fps: f64,
    pub slow_frame_ms: f64,
    pub worst_frame_ms: f64,
    /// Entre le geste dans l'interface et l'envoi de l'image à l'écran.
    pub delay_ms: f64,
    pub slow_delay_ms: f64,
    /// Temps de dessin, hors attente de l'écran.
    pub work_ms: f64,
}

impl Recorder {
    /// `gestures` : âge en millisecondes de chaque geste visible sur cette image.
    pub fn frame(&mut self, now: Instant, work: f64, gestures: impl Iterator<Item = f64>) {
        if let Some(last) = self.last_frame.replace(now) {
            self.intervals.push((now - last).as_secs_f64() * 1000.0);
        }
        self.work.push(work);
        self.delays.extend(gestures);
    }

    pub fn summary(mut self) -> Summary {
        let total: f64 = self.intervals.iter().sum();
        Summary {
            frames: self.work.len(),
            fps: if total > 0.0 {
                self.intervals.len() as f64 * 1000.0 / total
            } else {
                0.0
            },
            slow_frame_ms: quantile(&mut self.intervals, 0.99),
            worst_frame_ms: quantile(&mut self.intervals, 1.0),
            delay_ms: quantile(&mut self.delays, 0.5),
            slow_delay_ms: quantile(&mut self.delays, 0.99),
            work_ms: quantile(&mut self.work, 0.5),
        }
    }
}

/// Valeur sous laquelle se trouve la part `q` des mesures (0,5 : la médiane).
fn quantile(values: &mut [f64], q: f64) -> f64 {
    values.sort_by(f64::total_cmp);
    let rank = (values.len() as f64 * q).ceil() as usize;
    values
        .get(rank.saturating_sub(1))
        .copied()
        .unwrap_or_default()
}

/// Mémoire vive, en mégaoctets.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    pub app_mb: f64,
    /// Moteur web, dans des programmes séparés. Absent sous macOS, qui ne les rattache pas à Gisèle.
    pub webview_mb: Option<f64>,
}

pub fn memory() -> Memory {
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    let own = Pid::from_u32(std::process::id());
    let megabytes = |bytes: u64| bytes as f64 / (1024.0 * 1024.0);
    let is_descendant = |pid: Pid| {
        let parent = |pid: &Pid| system.process(*pid).and_then(|p| p.parent());
        // Limite de profondeur : un numéro de processus réutilisé pourrait former une boucle.
        std::iter::successors(parent(&pid), parent)
            .take(8)
            .any(|ancestor| ancestor == own)
    };
    let children: Vec<u64> = system
        .processes()
        .iter()
        .filter(|(pid, _)| is_descendant(**pid))
        .map(|(_, process)| process.memory())
        .collect();
    Memory {
        app_mb: system.process(own).map_or(0.0, |p| megabytes(p.memory())),
        webview_mb: (!children.is_empty()).then(|| megabytes(children.iter().sum())),
    }
}

/// Système, par exemple « Windows 11 » ou « macOS 15.2 », avec l'architecture du programme.
pub fn platform() -> String {
    let os = System::long_os_version().unwrap_or_else(|| std::env::consts::OS.into());
    format!("{} ({})", os.trim(), std::env::consts::ARCH)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn summarises_a_smooth_run_with_one_slow_frame() {
        let start = Instant::now();
        let mut recorder = Recorder::default();
        // 200 intervalles de 10 ms, puis un de 100 ms.
        for i in 0..=200 {
            let now = start + Duration::from_millis(i * 10);
            recorder.frame(now, 2.0, [20.0].into_iter());
        }
        recorder.frame(start + Duration::from_millis(2100), 2.0, std::iter::empty());
        let summary = recorder.summary();
        assert_eq!(summary.frames, 202);
        assert!((summary.fps - 201.0 / 2.1).abs() < 1e-6, "{}", summary.fps);
        assert!((summary.slow_frame_ms - 10.0).abs() < 1e-6);
        assert!((summary.worst_frame_ms - 100.0).abs() < 1e-6);
        assert_eq!((summary.delay_ms, summary.work_ms), (20.0, 2.0));
    }

    #[test]
    fn an_empty_run_gives_zeros() {
        assert_eq!(Recorder::default().summary(), Summary::default());
    }

    #[test]
    fn reads_its_own_memory() {
        assert!(memory().app_mb > 1.0);
        assert!(!platform().is_empty());
    }
}
