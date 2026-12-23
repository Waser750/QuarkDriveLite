use serde_json::{json, Value};
use std::{fs, io, path::PathBuf, sync::Mutex};
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow, Window};

// Store only normal client dimensions and DPI, never a monitor ID or desktop coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Layout {
    size: PhysicalSize<u32>,
    dpi: u32,
    maximized: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Self { size: PhysicalSize::new(1100, 645), dpi: 96, maximized: false }
    }
}

impl Layout {
    fn parse(bytes: &[u8]) -> Option<Self> {
        let data: Value = serde_json::from_slice(bytes).ok()?;
        let dimension = |key: &str| data[key].as_u64().filter(|v| (1..=65535).contains(v)).map(|v| v as u32);
        Some(Self {
            size: PhysicalSize::new(dimension("width")?, dimension("height")?),
            dpi: dimension("dpi").filter(|v| (48..=960).contains(v))?,
            maximized: data["maximized"].as_bool()?,
        })
    }

    fn fit(self, scale: f64, available: PhysicalSize<u32>) -> (PhysicalSize<u32>, PhysicalSize<u32>) {
        let min = PhysicalSize::new(
            ((825.0 * scale).round() as u32).min(available.width),
            ((510.0 * scale).round() as u32).min(available.height),
        );
        let scaled = |px: u32| (px as f64 * 96.0 * scale / self.dpi as f64).round() as u32;
        let size = PhysicalSize::new(
            scaled(self.size.width).clamp(min.width, available.width),
            scaled(self.size.height).clamp(min.height, available.height),
        );
        (min, size)
    }
}

pub struct Memory {
    file: PathBuf,
    layout: Mutex<Layout>,
}

impl Memory {
    pub fn load(file: PathBuf) -> Self {
        let layout = fs::metadata(&file).ok().filter(|m| m.is_file() && m.len() <= 4096)
            .and_then(|_| fs::read(&file).ok()).and_then(|bytes| Layout::parse(&bytes))
            .unwrap_or_default();
        Self { file, layout: Mutex::new(layout) }
    }

    pub fn restore(&self, win: &WebviewWindow) {
        let saved = *self.layout.lock().unwrap();
        if let (Ok(Some(monitor)), Ok(inner), Ok(outer)) =
            (win.current_monitor(), win.inner_size(), win.outer_size())
        {
            let area = monitor.work_area();
            let dx = outer.width.saturating_sub(inner.width);
            let dy = outer.height.saturating_sub(inner.height);
            let room = PhysicalSize::new(area.size.width.saturating_sub(dx), area.size.height.saturating_sub(dy));
            if room.width > 0 && room.height > 0 {
                let (min, size) = saved.fit(monitor.scale_factor(), room);
                let _ = win.set_min_size(Some(min.to_logical::<f64>(monitor.scale_factor())));
                let _ = win.set_size(size);
                let _ = win.set_position(PhysicalPosition::new(
                    area.position.x + ((room.width - size.width) / 2) as i32,
                    area.position.y + ((room.height - size.height) / 2) as i32,
                ));
            }
        }
        if saved.maximized {
            let _ = win.maximize();
        }
    }

    pub fn observe(&self, win: &Window) {
        if !matches!(win.is_minimized(), Ok(false)) {
            return;
        }
        match win.is_maximized() {
            Ok(true) => self.layout.lock().unwrap().maximized = true,
            Ok(false) => {
                if let (Ok(size), Ok(scale)) = (win.inner_size(), win.scale_factor()) {
                    if size.width > 0 && size.height > 0 {
                        *self.layout.lock().unwrap() = Layout {
                            size, dpi: (scale * 96.0).round() as u32, maximized: false,
                        };
                    }
                }
            }
            Err(_) => {}
        }
    }

    pub fn save(&self) -> io::Result<()> {
        let last = *self.layout.lock().unwrap();
        let data = json!({"width":last.size.width,"height":last.size.height,
                          "dpi":last.dpi,"maximized":last.maximized});
        let tmp = self.file.with_extension("json.new");
        fs::write(&tmp, data.to_string())?;
        fs::rename(tmp, &self.file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scaling_and_work_area() {
        let (min, size) = Layout::default().fit(1.75, PhysicalSize::new(3800, 2000));
        assert_eq!(size, PhysicalSize::new(1925, 1129));
        assert_eq!(min, PhysicalSize::new(1444, 893));
        let last = Layout { size: PhysicalSize::new(2100, 1400), dpi: 168, maximized: true };
        assert_eq!(last.fit(1.0, PhysicalSize::new(1900, 1060)).1, PhysicalSize::new(1200, 800));
        let small = PhysicalSize::new(790, 448);
        assert_eq!(last.fit(2.0, small), (small, small));
    }
    #[test]
    fn save_reopen_and_fallback() {
        let path = std::env::temp_dir().join(format!("qdl-test-{}.json",std::process::id()));
        assert!(!path.exists());
        let state = Memory::load(path.clone());
        let expected = Layout { size: PhysicalSize::new(1730, 998), dpi: 144, maximized: true };
        *state.layout.lock().unwrap() = expected;
        state.save().unwrap();
        assert_eq!(*Memory::load(path.clone()).layout.lock().unwrap(), expected);
        for bad in ["{", r#"{"width":20,"height":20,"dpi":0,"maximized":true}"#, "null"] {
            fs::write(&path, bad).unwrap();
            assert_eq!(*Memory::load(path.clone()).layout.lock().unwrap(), Layout::default());
        }
        fs::remove_file(path).unwrap();
    }
}
