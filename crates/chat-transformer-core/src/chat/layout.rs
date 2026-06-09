#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaneInterval {
    pub offset: f64,
    pub expire: f64,
}

/// Returns true when two intervals on the same lane overlap: [offset, expire).
pub fn lanes_overlap(a: LaneInterval, b: LaneInterval) -> bool {
    a.offset < b.expire && b.offset < a.expire
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CollisionPolicy {
    #[default]
    Skip,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lay_005_overlapping_intervals() {
        let a = LaneInterval {
            offset: 0.0,
            expire: 5.0,
        };
        let b = LaneInterval {
            offset: 3.0,
            expire: 8.0,
        };
        assert!(lanes_overlap(a, b));
    }

    #[test]
    fn lay_006_non_overlapping_intervals() {
        let a = LaneInterval {
            offset: 0.0,
            expire: 5.0,
        };
        let b = LaneInterval {
            offset: 5.0,
            expire: 10.0,
        };
        assert!(!lanes_overlap(a, b));
    }
}
