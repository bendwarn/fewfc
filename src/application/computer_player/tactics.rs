use crate::domain::Command;

const MAX_WEIGHT_ADJUSTMENT: i32 = 15;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct TacticalScores {
    pub survival: i32,
    pub pressure: i32,
    pub hand: i32,
    pub investment: i32,
    pub tempo: i32,
}

impl TacticalScores {
    pub(super) fn total(self) -> i32 {
        self.survival + self.pressure + self.hand + self.investment + self.tempo
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct TacticalWeights {
    pub urgency: i32,
    pub spare_capacity: i32,
    pub hand_scarcity: i32,
    pub next_poison_tick_lethal: bool,
    pub survival: i32,
    pub pressure: i32,
    pub hand: i32,
    pub investment: i32,
}

impl TacticalWeights {
    pub(super) fn new(reserve_percent: i32, hand_size: i32, next_poison_tick_lethal: bool) -> Self {
        let membership =
            |value: i32, low: i32, high: i32| 100 * (value.clamp(low, high) - low) / (high - low);
        let urgency = 100 - membership(reserve_percent, 0, 30);
        let spare_capacity = membership(reserve_percent, 45, 80);
        let hand_scarcity = 100 - membership(hand_size, 1, 4);
        let finishing = i32::from(next_poison_tick_lethal) * 100;
        Self {
            urgency,
            spare_capacity,
            hand_scarcity,
            next_poison_tick_lethal,
            survival: 100 + MAX_WEIGHT_ADJUSTMENT * urgency.max(finishing) / 100,
            pressure: 100 - MAX_WEIGHT_ADJUSTMENT * finishing / 100,
            hand: 100 + MAX_WEIGHT_ADJUSTMENT * hand_scarcity.min(100 - urgency) / 100,
            investment: 100 + MAX_WEIGHT_ADJUSTMENT * (spare_capacity - urgency) / 100,
        }
    }

    pub(super) fn delta(self, before: TacticalScores, after: TacticalScores) -> TacticalScores {
        let weighted = |before, after, weight| ((after - before) * weight) / 100;
        TacticalScores {
            survival: weighted(before.survival, after.survival, self.survival),
            pressure: weighted(before.pressure, after.pressure, self.pressure),
            hand: weighted(before.hand, after.hand, self.hand),
            investment: weighted(before.investment, after.investment, self.investment),
            tempo: after.tempo - before.tempo,
        }
    }
}

#[derive(Debug, serde::Serialize)]
pub struct TacticalTrace {
    pub weights: TacticalWeights,
    pub branches: Vec<TacticalBranch>,
}

#[derive(Debug, serde::Serialize)]
pub struct TacticalBranch {
    pub command: Command,
    pub selected: bool,
    pub worlds: Vec<Option<TacticalWorld>>,
    pub comparison_gain: Option<f64>,
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct TacticalWorld {
    pub scores: Option<TacticalScores>,
    pub reward: i32,
    pub lost_before_next_action: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_weights_move_monotonically_with_reserve_and_hand_size() {
        let weights = |reserve, hand| TacticalWeights::new(reserve, hand, false);
        for reserve in -5..=100 {
            let current = weights(reserve, 1);
            let next = weights(reserve + 1, 1);
            assert!(current.survival >= next.survival);
            assert!(current.investment <= next.investment);
            assert!(current.hand >= weights(reserve, 2).hand);
        }
        let healthy = weights(90, 1);
        let poisoned_next = TacticalWeights::new(90, 1, true);
        assert_eq!(poisoned_next.survival, 115);
        assert_eq!(poisoned_next.pressure, 85);
        assert_eq!(healthy.investment, 115);
    }
}
