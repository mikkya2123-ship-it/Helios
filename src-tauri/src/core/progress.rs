use crate::core::models::ProgressEvent;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug)]
struct Inner {
    stage: String,
    label: String,
    current: u64,
    total: u64,
    last_emit: Instant,
    last_percent: f64,
    last_stage: String,
}

#[derive(Clone)]
pub struct Progress {
    callback: Option<Arc<dyn Fn(ProgressEvent) + Send + Sync>>,
    inner: Arc<Mutex<Inner>>,
}

impl Default for Progress {
    fn default() -> Self {
        Self::none()
    }
}

impl Progress {
    pub fn none() -> Self {
        Self {
            callback: None,
            inner: Arc::new(Mutex::new(Inner {
                stage: String::new(),
                label: String::new(),
                current: 0,
                total: 0,
                last_emit: Instant::now()
                    .checked_sub(Duration::from_secs(10))
                    .unwrap_or_else(Instant::now),
                last_percent: -1.0,
                last_stage: String::new(),
            })),
        }
    }

    pub fn new<F>(callback: F) -> Self
    where
        F: Fn(ProgressEvent) + Send + Sync + 'static,
    {
        Self {
            callback: Some(Arc::new(callback)),
            inner: Arc::new(Mutex::new(Inner {
                stage: String::new(),
                label: String::new(),
                current: 0,
                total: 0,
                last_emit: Instant::now()
                    .checked_sub(Duration::from_secs(10))
                    .unwrap_or_else(Instant::now),
                last_percent: -1.0,
                last_stage: String::new(),
            })),
        }
    }

    fn dispatch(&self, ev: ProgressEvent) {
        if let Some(cb) = &self.callback {
            cb(ev);
        }
    }

    fn build(inner: &Inner, done: bool, error: Option<String>) -> ProgressEvent {
        let indeterminate = inner.total == 0;
        let percent = if inner.total == 0 {
            0.0
        } else {
            ((inner.current as f64 / inner.total as f64) * 100.0).clamp(0.0, 100.0)
        };
        ProgressEvent {
            stage: inner.stage.clone(),
            label: inner.label.clone(),
            current: inner.current,
            total: inner.total,
            percent: (percent * 10.0).round() / 10.0,
            indeterminate,
            done,
            error,
        }
    }

    pub fn stage(&self, stage: &str, label: &str, total: u64) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.stage = stage.to_string();
            inner.label = label.to_string();
            inner.current = 0;
            inner.total = total;
            inner.last_stage = stage.to_string();
            inner.last_percent = 0.0;
            inner.last_emit = Instant::now();
            let ev = Self::build(&inner, false, None);
            drop(inner);
            self.dispatch(ev);
        }
    }

    pub fn set_label(&self, label: &str) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.label = label.to_string();
            inner.last_emit = Instant::now();
            let ev = Self::build(&inner, false, None);
            drop(inner);
            self.dispatch(ev);
        }
    }

    pub fn set_total(&self, total: u64) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.total = total;
            inner.current = 0;
            inner.last_percent = 0.0;
            let ev = Self::build(&inner, false, None);
            drop(inner);
            self.dispatch(ev);
        }
    }

    pub fn advance(&self, delta: u64) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.current = inner.current.saturating_add(delta);
            let now = Instant::now();
            let ev = Self::build(&inner, false, None);
            let should = ev.percent - inner.last_percent >= 0.35
                || now.duration_since(inner.last_emit) >= Duration::from_millis(120);
            if should {
                inner.last_emit = now;
                inner.last_percent = ev.percent;
                drop(inner);
                self.dispatch(ev);
            }
        }
    }

    pub fn set_current(&self, current: u64) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.current = current;
            let ev = Self::build(&inner, false, None);
            drop(inner);
            self.dispatch(ev);
        }
    }

    pub fn done(&self, label: &str) {
        if let Ok(mut inner) = self.inner.lock() {
            if inner.total > 0 {
                inner.current = inner.total;
            }
            inner.label = label.to_string();
            let ev = Self::build(&inner, true, None);
            drop(inner);
            self.dispatch(ev);
        }
    }

    pub fn fail(&self, label: &str, error: &str) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.label = label.to_string();
            let ev = Self::build(&inner, true, Some(error.to_string()));
            drop(inner);
            self.dispatch(ev);
        }
    }
}
