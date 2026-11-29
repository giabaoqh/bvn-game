//! BVN Native Online — Phase 3 Native Engine & Bevy Renderer library.

pub mod animation;
pub mod app_state;
pub mod asset_root;
pub mod assets;
pub mod assist;
pub mod audio;
pub mod character;
pub mod combat;
pub mod config;
pub mod debug;
pub mod input;
pub mod netcode;
pub mod rendering;
pub mod simulation;
pub mod stage;
pub mod ui;

/// Prototype deterministic simulation preserved from Phase 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    pub left: bool,
    pub right: bool,
    pub attack: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fighter {
    pub x: i32,
    pub hp: u16,
    pub cooldown: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub frame: u64,
    pub players: [Fighter; 2],
}

impl Default for Match {
    fn default() -> Self {
        Self {
            frame: 0,
            players: [
                Fighter {
                    x: 200,
                    hp: 100,
                    cooldown: 0,
                },
                Fighter {
                    x: 600,
                    hp: 100,
                    cooldown: 0,
                },
            ],
        }
    }
}

impl Match {
    pub fn step(&mut self, input: [Input; 2]) {
        if self.players.iter().any(|p| p.hp == 0) {
            return;
        }
        for (p, i) in self.players.iter_mut().zip(input) {
            p.x = (p.x + 4 * (i.right as i32 - i.left as i32)).clamp(0, 800);
            p.cooldown = p.cooldown.saturating_sub(1);
        }
        let near = (self.players[0].x - self.players[1].x).abs() <= 60;
        let mut hits = [false; 2];
        for i in 0..2 {
            if input[i].attack && self.players[i].cooldown == 0 {
                self.players[i].cooldown = 15;
                hits[i] = near;
            }
        }
        for i in 0..2 {
            if hits[i] {
                self.players[1 - i].hp = self.players[1 - i].hp.saturating_sub(10);
            }
        }
        self.frame += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_is_deterministic() {
        let mut a = Match::default();
        let snapshot = a.clone();
        let inputs = [
            Input {
                right: true,
                ..Default::default()
            },
            Input {
                left: true,
                ..Default::default()
            },
        ];
        for _ in 0..50 {
            a.step(inputs);
        }
        let mut b = snapshot;
        for _ in 0..50 {
            b.step(inputs);
        }
        assert_eq!(a, b);
    }
}
