//! Rollback tuning configuration and validation for 60 Hz deterministic netcode.

use crate::simulation::SIMULATION_HZ;
use serde::{Deserialize, Serialize};

pub const DEFAULT_INPUT_DELAY: usize = 2;
pub const DEFAULT_MAX_PREDICTION_WINDOW: usize = 8;
pub const DEFAULT_SYNCTEST_CHECK_DISTANCE: usize = 2;
pub const DEFAULT_DESYNC_DETECTION_INTERVAL: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollbackTuningConfig {
    pub fps: usize,
    pub input_delay: usize,
    pub max_prediction_window: usize,
    pub check_distance: usize,
    pub desync_detection_interval: u32,
    pub max_frames_behind: usize,
    pub catchup_speed: usize,
}

impl Default for RollbackTuningConfig {
    fn default() -> Self {
        Self {
            fps: SIMULATION_HZ as usize,
            input_delay: DEFAULT_INPUT_DELAY,
            max_prediction_window: DEFAULT_MAX_PREDICTION_WINDOW,
            check_distance: DEFAULT_SYNCTEST_CHECK_DISTANCE,
            desync_detection_interval: DEFAULT_DESYNC_DETECTION_INTERVAL,
            max_frames_behind: 10,
            catchup_speed: 1,
        }
    }
}

impl RollbackTuningConfig {
    pub fn synctest(check_distance: usize) -> Self {
        let check_distance = check_distance.max(1);
        Self {
            input_delay: 0,
            max_prediction_window: DEFAULT_MAX_PREDICTION_WINDOW.max(check_distance + 1),
            check_distance,
            ..Self::default()
        }
    }

    pub fn with_input_delay(mut self, delay: usize) -> Self {
        self.input_delay = delay;
        self
    }

    pub fn with_max_prediction_window(mut self, window: usize) -> Self {
        self.max_prediction_window = window;
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.fps != SIMULATION_HZ as usize {
            return Err(format!(
                "rollback fps {} must match SIMULATION_HZ {}",
                self.fps, SIMULATION_HZ
            ));
        }
        if self.max_prediction_window == 0 || self.max_prediction_window > 16 {
            return Err(format!(
                "max_prediction_window {} out of safe range 1..=16",
                self.max_prediction_window
            ));
        }
        if self.input_delay > 8 {
            return Err(format!(
                "input_delay {} exceeds reasonable range 0..=8",
                self.input_delay
            ));
        }
        if self.check_distance > self.max_prediction_window {
            return Err(format!(
                "check_distance {} cannot exceed max_prediction_window {}",
                self.check_distance, self.max_prediction_window
            ));
        }
        Ok(())
    }
}
