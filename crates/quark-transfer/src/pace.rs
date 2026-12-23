//! Sustained throughput guard. Rates use confirmed bytes, not probe estimates.
#[derive(Default)]
pub(crate) struct Pace {
    previous: Option<f64>,
    stable: f64,
    slow: u8,
}

const MIB: u64 = 1 << 20;

impl Pace {
    // One interval is normally two seconds. Establish a reference only from
    // consecutive windows; a single short burst must never set the target.
    pub(crate) fn sample(&mut self, rate: f64, left: u64, cooling: bool) -> bool {
        let Some(prev) = self.previous.replace(rate) else { return false };
        let pair = (prev + rate) * 0.5;
        let low = self.stable > 0.0 && pair < self.stable * 0.68;
        self.slow = if low { self.slow.saturating_add(1) } else { 0 };
        self.stable = (self.stable * 0.995).max(rate.min(prev));
        !cooling && self.slow >= 3 && left >= 96 * MIB && left as f64 > pair * 6.0
    }
}

// Refresh one outstanding range first when other workers are still moving.
// Don't interrupt a mere imbalance: even a slow stream can add useful bytes.
pub(crate) fn stalled(seconds: u64, others: u64, last_range: bool) -> bool {
    seconds >= 4 && (last_range || others >= 4 * MIB)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn replay(rates: &[u64], left: u64, cooling: bool) -> bool {
        let mut guard = Pace::default();
        rates.iter().any(|n| guard.sample((n*MIB) as f64, left*MIB, cooling))
    }
    #[test]
    fn sustained_drop() {
        assert!(replay(&[39,41,40,18,18,18,18],512,false));
        assert!(replay(&[26,27,28,16,16,16,16,16],512,false));
        assert!(replay(&[18,18,0,0,0],512,false));
    }
    #[test]
    fn ignore_burst_dip_cooldown_and_tail() {
        assert!(!replay(&[63,20,20,20,20,20,20],512,false));
        assert!(!replay(&[40,40,18,10,40,39],512,false));
        assert!(!replay(&[40,40,18,18,18,18],512,true));
        assert!(!replay(&[40,40,18,18,18,18],100,false));
        assert!(!replay(&[40,40,0,0,0],60,false));
        assert!(!stalled(4,0,false) && !stalled(2,16*MIB,false) && stalled(4,8*MIB,false));
        assert!(stalled(4,0,true) && !stalled(3,0,true));
    }
}

// A partial trial is only considered after both workers returned usable bytes.
pub(crate) fn decide(names:[&str;2], scores:[f64;2], degraded:Option<(&str,f64)>) -> usize {
    if let Some((old,recent)) = degraded {
        if old == names[0] {
            // Do not bounce back to the same route on a short startup burst.
            // Require headroom above committed speed, and reject a poor challenger.
            // Two probes face four live workers. If the challenger is much
            // faster in a matched pair, require only 70% of the four-lane
            // total (40% headroom per worker) to avoid a false veto.
            let strong = scores[1] > scores[0] * 1.40 && scores[1] > recent * 0.70;
            return usize::from(strong || (scores[1] > recent * 1.15 && scores[1] >= scores[0] * 0.80));
        }
        return usize::from(scores[1] > scores[0] * 1.10);
    }
    if names[0]=="网卡 IPv6" {return usize::from(scores[0] < scores[1]*0.80)}
    if names[1]=="网卡 IPv6" {return usize::from(scores[1] >= scores[0]*0.80)}
    let physical=|name:&str|name=="网卡 IPv4";
    let margin=if physical(names[1]) && !physical(names[0]) {1.0/1.10} else {1.10};
    usize::from(scores[1] > scores[0]*margin)
}

#[derive(Default)]
pub(crate) struct WeakStart {
    ticks:u8,
    weak:u8,
}
impl WeakStart {
    pub(crate) fn sample(&mut self,rate:f64,alternate:f64,left:u64)->bool {
        self.ticks=self.ticks.saturating_add(1);
        let floor=(0.70*alternate).min(18_000_000.0);
        self.weak=if rate<floor {self.weak.saturating_add(1)} else {0};
        self.ticks<=12 && self.weak>=5 && left>=256*MIB && left as f64>rate*10.0
    }
}
#[cfg(test)]
mod entry_tests {
    use super::*;
    #[test]
    fn guard(){
        let mut s=WeakStart::default();
        for _ in 0..4 {assert!(!s.sample(12e6,26e6,512*MIB))}
        assert!(!s.sample(23e6,26e6,512*MIB));
        for _ in 0..4 {assert!(!s.sample(12e6,26e6,512*MIB))}
        assert!(s.sample(12e6,26e6,512*MIB));
        assert!(!s.sample(12e6,26e6,128*MIB));
        assert!(!s.sample(12e6,0.0,512*MIB));
        for _ in 0..10 {assert!(!s.sample(8e6,26e6,512*MIB))}
    }
    #[test]
    fn prefer_and_recover(){
        let a="网卡 IPv6";let b="网卡 IPv4";
        assert_eq!(decide([a,b],[24.0,30.0],None),0);
        assert_eq!(decide([b,a],[30.0,24.0],None),1);
        assert_eq!(decide([b,a],[30.0,18.0],None),0);
        assert_eq!(decide([a,b],[30.0,27.0],Some((a,14.0))),1);
        assert_eq!(decide([a,b],[30.0,27.0],Some((a,25.0))),0);
        assert_eq!(decide([a,b],[8.92,17.59],Some((a,17.74))),1);
        assert_eq!(decide([a,b],[6.0,11.0],Some((a,17.74))),0);
    }
}
