//! Compare sustained speed against a stable reference. A short dip must
//! survive a confirmation window unless all useful progress has stopped.
#[derive(Default)]
pub(crate) struct Guard {
    prev: Option<f64>,
    stable: f64,
    low: u8,
    cold: u8,
    samples: u32,
    idle: u8,
}
impl Guard {
    pub(crate) fn slow(&mut self, rate:f64, left:u64) -> Option<f64> {
        self.samples+=1;
        self.cold=if rate<8_000_000.0 {self.cold.saturating_add(1)} else {0};
        self.idle=if rate==0.0 {self.idle.saturating_add(1)} else {0};
        let prev=self.prev.replace(rate)?;
        let avg=(prev+rate)/2.0;
        self.stable=(self.stable*0.995).max(prev.min(rate));
        // Require both a weak rolling mean and a weak most recent window.
        self.low=if avg<0.68*self.stable && rate<0.75*self.stable {
            self.low.saturating_add(1)
        } else {0};
        let cold=self.samples<=12 && self.cold>=6;
        let stalled=self.idle>=3;
        if left<256<<20 || left as f64<=avg*12.0 {return None}
        if stalled || cold || self.low>=5 {
            // Keep an alternative only if it also clears a fraction of our
            // pre-drop baseline. Cap that requirement for a full outage.
            let prior=if stalled {0.0} else {self.stable*0.70};
            Some(avg.max(prior).max(250_000.0))
        } else {None}
    }
}
pub(crate) fn undo(bytes:u64, elapsed:f64, reference:f64, left:u64) -> bool {
    elapsed>=8.0 && left>=128<<20 && (bytes as f64)<reference*elapsed*1.08
}
#[cfg(test)]
mod tests {
    use super::*;
    fn feed(r:&[u32],left:u64)->Option<f64>{
        let mut g=Guard::default();
        r.iter().find_map(|x|g.slow(*x as f64*1e6,left<<20))
    }
    #[test] fn recovery(){
        assert!(feed(&[40,41,40,18,18,18,18,38,40],512).is_none());
        assert!(feed(&[60,20,20,20,20,20,20,20],512).is_none());
        assert!(feed(&[40,41,40,18,18,18,18,18,18,18],128).is_none());
    }
    #[test] fn persistent(){
        let threshold=feed(&[40,41,40,18,18,18,18,18,18,18],512).unwrap();
        assert!(threshold>25e6 && threshold<29e6);
        assert!(undo(180_000_000,8.0,threshold,256<<20));
        assert!(!undo(270_000_000,8.0,threshold,256<<20));
        assert!(feed(&[6;6],512).is_some());
    }
    #[test] fn outage(){
        assert!(feed(&[39,40,0,0,0],512).is_some());
        assert!(feed(&[39,40,0,0,36],512).is_none());
    }
}
