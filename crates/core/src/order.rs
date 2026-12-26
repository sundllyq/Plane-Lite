//! 先后规则。“我来做”和“交给别人”各排各的，亲手挪过的不动。

#[derive(Clone, Debug)]
pub struct Live {
    pub id: i64,
    pub given: bool,
    pub pinned: bool,
    pub doing: bool,
    pub due: Option<String>,
    pub waits_for: Option<i64>,
}

/// 新的一件放在第几个：有时间的按时间插，没时间的放到自己那一段最后
pub fn slot(live: &[Live], given: bool, due: Option<&str>) -> usize {
    let by_due = due.and_then(|due| {
        live.iter().position(|t| {
            t.given == given && !t.pinned && !t.doing && t.due.as_deref().is_none_or(|d| d > due)
        })
    });
    by_due
        .or_else(|| live.iter().rposition(|t| t.given == given).map(|i| i + 1))
        .unwrap_or(if given { live.len() } else { 0 })
}

/// 内置规则：在做的在前，再按时间从近到远；要等别的事的，排到那件后面
pub fn arrange(live: &[Live]) -> Vec<i64> {
    each_segment(live, |free| {
        let mut out: Vec<&Live> = free.to_vec();
        out.sort_by_key(|t| (!t.doing, t.due.is_none(), t.due.clone()));
        for t in out.clone() {
            let at = out.iter().position(|x| x.id == t.id).unwrap();
            if let Some(b) = t.waits_for.and_then(|w| out.iter().position(|x| x.id == w)).filter(|b| *b > at) {
                out.remove(at);
                out.insert(b, t);
            }
        }
        out.iter().map(|t| t.id).collect()
    })
}

/// 按 Agent 给的先后排。没提到的（比如它排的时候新记的），有时间的按时间插，其余接在后面
pub fn follow(live: &[Live], wanted: &[i64]) -> Vec<i64> {
    each_segment(live, |free| {
        let mut out: Vec<Live> = vec![];
        for id in wanted {
            if let Some(t) = free.iter().find(|t| t.id == *id).filter(|_| !out.iter().any(|x| x.id == *id)) {
                out.push((*t).clone());
            }
        }
        for t in free {
            if !out.iter().any(|x| x.id == t.id) {
                let at = if t.due.is_some() { slot(&out, t.given, t.due.as_deref()) } else { out.len() };
                out.insert(at, (*t).clone());
            }
        }
        out.iter().map(|t| t.id).collect()
    })
}

/// 两段分开排，再把挪过的按原来的第几位插回去
fn each_segment(live: &[Live], sort: impl Fn(&[&Live]) -> Vec<i64>) -> Vec<i64> {
    let mut all = vec![];
    for given in [false, true] {
        let seg: Vec<&Live> = live.iter().filter(|t| t.given == given).collect();
        let free: Vec<&Live> = seg.iter().copied().filter(|t| !t.pinned).collect();
        let mut out = sort(&free);
        for (i, t) in seg.iter().enumerate().filter(|(_, t)| t.pinned) {
            out.insert(i.min(out.len()), t.id);
        }
        all.extend(out);
    }
    all
}

/// 插在第 `at` 个位置要用的数；前后挤得太紧就返回 None，由调用方重新编号
pub fn rank_at(ranks: &[f64], at: usize) -> Option<f64> {
    let next = ranks.get(at).copied();
    match (at.checked_sub(1).map(|i| ranks[i]), next) {
        (None, None) => Some(1.0),
        (Some(a), None) => Some(a + 1.0),
        (None, Some(b)) => Some(b - 1.0),
        (Some(a), Some(b)) => Some((a + b) / 2.0).filter(|_| b - a > 1e-6),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: i64, due: &str) -> Live {
        Live { id, given: false, pinned: false, doing: false, due: (!due.is_empty()).then(|| due.into()), waits_for: None }
    }

    #[test]
    fn built_in_rule() {
        let live = [t(1, ""), t(2, "2026-12-28"), Live { doing: true, ..t(3, "") }, t(4, "2026-12-24"), t(5, "")];
        assert_eq!(arrange(&live), [3, 4, 2, 1, 5]);
    }

    #[test]
    fn waiting_goes_after_the_other() {
        let live = [Live { waits_for: Some(2), ..t(1, "2026-12-24") }, t(3, "2026-12-25"), t(2, "2026-12-26")];
        assert_eq!(arrange(&live), [3, 2, 1]);
    }

    #[test]
    fn pinned_stays_and_segments_are_apart() {
        let live = [
            t(1, ""),
            Live { pinned: true, ..t(2, "") },
            t(3, "2026-12-24"),
            Live { given: true, ..t(4, "2026-12-30") },
            Live { given: true, ..t(5, "2026-12-23") },
        ];
        assert_eq!(arrange(&live), [3, 2, 1, 5, 4]);
        assert_eq!(follow(&live, &[1, 3, 4]), [1, 2, 3, 5, 4]);
    }

    #[test]
    fn follow_keeps_what_was_not_mentioned() {
        // 7 是排的过程中新记的，明天要；8 没时间；99 已经不在了
        let live = [t(1, ""), t(2, ""), t(3, "2026-12-28"), t(7, "2026-12-24"), t(8, "")];
        assert_eq!(follow(&live, &[3, 99, 1, 1, 2]), [7, 3, 1, 2, 8]);
    }

    #[test]
    fn slot_by_due() {
        let live = [Live { doing: true, ..t(1, "") }, t(2, "2026-12-24"), t(3, "2026-12-28"), t(4, "")];
        assert_eq!(slot(&live, false, Some("2026-12-25")), 2);
        assert_eq!(slot(&live, false, None), 4);
        assert_eq!(slot(&live, true, None), 4);
        assert_eq!(slot(&[], false, Some("2026-12-25")), 0);
    }

    #[test]
    fn ranks() {
        assert_eq!(rank_at(&[], 0), Some(1.0));
        assert_eq!(rank_at(&[1.0, 2.0], 1), Some(1.5));
        assert_eq!(rank_at(&[1.0, 2.0], 2), Some(3.0));
        assert_eq!(rank_at(&[1.0, 1.0 + 1e-9], 1), None);
    }
}
