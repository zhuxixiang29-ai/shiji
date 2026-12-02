//! 简化 SM-2 间隔重复算法。
//! 初始 ease=2.5，quality ∈ 0..5；q<3 重置 interval=1/reps=0；
//! q>=3 时 interval = 1（第1次）/ 3（第2次）/ round(prev*ease)（第3次起）。

pub struct GradeOutcome {
    pub ease: f64,
    pub interval: i64,
    pub reps: i64,
}

pub fn grade(ease: f64, interval: i64, reps: i64, quality: i64) -> GradeOutcome {
    let q = quality.clamp(0, 5);
    if q < 3 {
        return GradeOutcome {
            ease,
            interval: 1,
            reps: 0,
        };
    }
    let new_reps = reps + 1;
    let new_interval = match new_reps {
        1 => 1,
        2 => 3,
        _ => ((interval as f64) * ease).round() as i64,
    };
    let delta = 0.1 - (5 - q) as f64 * (0.08 + (5 - q) as f64 * 0.02);
    let new_ease = (ease + delta).max(1.3);
    GradeOutcome {
        ease: new_ease,
        interval: new_interval,
        reps: new_reps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_pass_interval_is_1() {
        let o = grade(2.5, 0, 0, 4);
        assert_eq!(o.interval, 1);
        assert_eq!(o.reps, 1);
    }

    #[test]
    fn second_pass_interval_is_3() {
        let o = grade(2.5, 1, 1, 4);
        assert_eq!(o.interval, 3);
    }

    #[test]
    fn failure_resets_to_1_day() {
        let o = grade(2.5, 10, 5, 2);
        assert_eq!(o.interval, 1);
        assert_eq!(o.reps, 0);
    }

    #[test]
    fn interval_grows_with_ease() {
        let o = grade(2.5, 3, 2, 5);
        assert!(o.interval > 3);
        assert!(o.ease > 2.5);
    }

    #[test]
    fn ease_has_floor() {
        let mut e = 2.5;
        let mut i = 1;
        let mut r = 0;
        for _ in 0..30 {
            let o = grade(e, i, r, 3);
            e = o.ease;
            i = o.interval;
            r = o.reps;
        }
        assert!(e >= 1.3);
    }
}
