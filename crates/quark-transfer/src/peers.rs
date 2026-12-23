//! One scoreboard per selection round. Never persist endpoint addresses.
//! Samples are committed bytes. Probes and throttled downloads do not vote.
use std::net::IpAddr;

#[derive(Clone, Copy, Default)]
struct Lane {
    ip: Option<IpAddr>,
    bytes: u64,
    rate: f64,
    baseline: f64,
    weak: u8,
    age: u8,
}
#[derive(Default)]
pub(crate) struct Watch {
    lanes: [Lane; 4],
    pending: Option<(usize,IpAddr,IpAddr)>,
    cooldown: u8,
    broad:u8,
    count: u8,
}

impl Watch {
    pub fn connected(&mut self, slot:usize, ip:Option<IpAddr>) {
        if self.lanes[slot].ip != ip {
            self.lanes[slot] = Lane {ip,..Lane::default()};
            if self.pending.is_some_and(|p|p.0==slot) {self.pending=None}
        }
    }
    pub fn add(&mut self, slot:usize, n:u64) {self.lanes[slot].bytes += n}
    pub fn take(&mut self, slot:usize) -> Option<IpAddr> {
        let (index,old,ip) = self.pending?;
        if slot != index || self.lanes[index].ip != Some(old) {return None}
        self.pending=None;
        self.count+=1;
        self.cooldown=4;
        for lane in &mut self.lanes {lane.weak=0;}
        self.lanes[index]=Lane::default();
        Some(ip)
    }
    pub fn snapshot(&self)->(bool,[f64;4]) {
        (self.broad>0,self.lanes.map(|l|l.rate))
    }
    pub fn widespread(&self)->bool {self.broad>=4}
    pub fn tick(&mut self, seconds:f64, remaining:u64) -> bool {
        // Expire a suggestion not consumed within the previous interval.
        self.pending=None;
        self.cooldown=self.cooldown.saturating_sub(1);
        for lane in &mut self.lanes {
            let rate=std::mem::take(&mut lane.bytes) as f64 / seconds.max(0.1);
            lane.baseline=(lane.baseline*0.985).max(rate.min(lane.rate));
            lane.rate=rate;
            lane.age=lane.age.saturating_add(1);
        }
        // Suppress a peer migration if at least three workers have
        // simultaneously lost speed relative to their own stable baselines.
        let widespread=self.lanes.iter().filter(|lane|lane.ip.is_some() && lane.age>=4 &&
            lane.baseline>=3_000_000.0 && lane.rate<lane.baseline*0.72).count()>=3;
        self.broad=if widespread {self.broad.saturating_add(1)}else{0};
        if widespread {
            for lane in &mut self.lanes {lane.weak=0}
            return false
        }
        if self.count>=1 || remaining < 96<<20 || self.lanes.iter().any(|x|x.ip.is_none()) {
            return false
        }
        let lanes=self.lanes;
        let mut chosen=None;
        let mut worst=1.0;
        for (index,lane) in lanes.iter().enumerate() {
            let src=lane.ip.unwrap();
            let mut best=None;
            let mut target_rate=0.0;
            let mut same=0;
            let mut weak=0;
            for other in lanes {
                if other.ip==Some(src) {
                    same+=1;
                    if other.rate < other.baseline*0.61 {weak+=1;}
                } else if other.rate.min(other.baseline)>target_rate && other.age>=3 {
                    target_rate=other.rate.min(other.baseline);
                    best=other.ip;
                }
            }
            let ratio=lane.rate/target_rate.max(1.0);
            // Require both loss vs our own history and a proven alternative.
            // A single stray connection needs more evidence than a whole peer.
            let cluster=same>=2 && weak==same;
            let poor=lane.age>=4 && target_rate>=3_000_000.0 && lane.rate>0.0
                && lane.rate<lane.baseline*0.61 && ratio<if cluster {0.58} else {0.40};
            let streak=if poor {lane.weak.saturating_add(1)} else {0};
            self.lanes[index].weak=streak;
            if streak>=if cluster {2} else {3} && ratio<worst {
                if let Some(target)=best {
                    chosen=Some((index,src,target));
                    worst=ratio;
                }
            }
        }
        if self.cooldown==0 {self.pending=chosen}
        self.pending.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn warm()->Watch {
        let mut w=Watch::default();
        for i in 0..4 {w.connected(i,Some(if i<2 {"2400::1"}else{"2400::2"}.parse().unwrap()))}
        for _ in 0..4 {assert!(!tick(&mut w,[10;4]))}
        w
    }
    fn tick(w:&mut Watch,mb:[u64;4])->bool {
        for (i,x) in mb.iter().enumerate(){w.add(i,x*2_000_000)}
        w.tick(2.0,400<<20)
    }
    #[test] fn peer_before_individual(){
        let mut w=warm();
        assert!(!tick(&mut w,[10,9,2,3]));
        assert!(tick(&mut w,[10,9,2,3]));
        assert_eq!(w.take(1),None);
        assert_eq!(w.take(2),Some("2400::1".parse().unwrap()));
        assert_eq!(w.take(3),None);
        w.connected(2,Some("2400::1".parse().unwrap()));
        assert!(!tick(&mut w,[10,9,10,3]));
        assert!(!tick(&mut w,[10,9,10,3]));
        assert!(!tick(&mut w,[10,9,10,3]));
        assert!(w.take(3).is_none());
    }
    #[test] fn single_and_recovery(){
        let mut w=warm();
        for _ in 0..2 {assert!(!tick(&mut w,[10,10,2,10]))}
        assert!(!tick(&mut w,[10;4]));
        for _ in 0..2 {assert!(!tick(&mut w,[10,10,2,10]))}
        assert!(tick(&mut w,[10,10,2,10]));
        w.connected(2,None);
        assert_eq!(w.take(2),None);
    }
    #[test] fn broad_drop_with_outlier(){
        let mut w=warm();
        for _ in 0..4 {assert!(!tick(&mut w,[1,5,5,5]))}
        assert!(w.widespread());
        assert!(!tick(&mut w,[10,10,10,10]));
        assert!(!w.widespread());
    }
    #[test] fn common_slow_or_initial_imbalance(){
        let mut w=warm();
        for _ in 0..8 {assert!(!tick(&mut w,[2;4]))}
        let mut w=warm();
        w.connected(0,None);w.connected(0,Some("2400::1".parse().unwrap()));
        for _ in 0..8 {assert!(!tick(&mut w,[1,10,10,10]))}
    }
}
