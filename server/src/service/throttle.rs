use std::{
  sync::Mutex,
  time::{Duration, Instant},
};

pub struct Throttle {
  window: Duration,
  max_failures: u32,
  state: Mutex<Option<(Instant, u32)>>,
}

impl Throttle {
  pub const fn new(window: Duration, max_failures: u32) -> Self {
    Self { window, max_failures, state: Mutex::new(None) }
  }

  pub fn allowed(&self) -> bool {
    let state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match *state {
      Some((started, failures)) if started.elapsed() < self.window => failures < self.max_failures,
      _ => true,
    }
  }

  pub fn failed(&self) {
    let mut state = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match *state {
      Some((started, ref mut failures)) if started.elapsed() < self.window => *failures += 1,
      _ => *state = Some((Instant::now(), 1)),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn blocks_after_too_many_failures_until_the_window_passes() {
    let throttle = Throttle::new(Duration::from_millis(50), 2);
    throttle.failed();
    assert!(throttle.allowed());
    throttle.failed();
    assert!(!throttle.allowed());
    std::thread::sleep(Duration::from_millis(60));
    assert!(throttle.allowed());
  }
}
