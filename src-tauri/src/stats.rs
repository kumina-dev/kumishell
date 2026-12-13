use serde::Serialize;
use std::{
    thread,
    time::{Duration, Instant},
};
use sysinfo::{Disks, Networks, System};
use tauri::{AppHandle, Emitter};

#[derive(Serialize, Clone)]
struct Disk {
    name: String,
    free: u64,
    total: u64,
}

#[derive(Serialize, Clone)]
struct Stats {
    cpu: f32,
    gpu: f64,
    ram_used: u64,
    ram_total: u64,
    disks: Vec<Disk>,
    down: u64,
    up: u64,
}

pub fn start(app: AppHandle) {
    thread::spawn(move || {
        let (Ok(mut sys), Ok(mut disks), Ok(mut nets)) = (
            System::new(),
            Disks::new_with_refreshed_list(),
            Networks::new_with_refreshed_list(),
        ) else {
            return;
        };
        let mut gpu = gpu::Gpu::new();
        let mut last = Instant::now();

        loop {
            thread::sleep(Duration::from_secs(1));
            sys.refresh_cpu_usage();
            sys.refresh_memory();
            disks.refresh(true);
            nets.refresh(true);

            let secs = last.elapsed().as_secs_f64().max(0.001);
            last = Instant::now();
            let (rx, tx) = nets.iter().fold((0u64, 0u64), |(r, t), (_, d)| {
                (r + d.received(), t + d.transmitted())
            });

            let stats = Stats {
                cpu: sys.global_cpu_usage(),
                gpu: gpu.as_mut().map(|g| g.usage()).unwrap_or(0.0),
                ram_used: sys.used_memory(),
                ram_total: sys.total_memory(),
                disks: disks
                    .iter()
                    .filter_map(|d| {
                        let mount = d.mount_point().to_string_lossy().to_string();
                        ["C:\\", "D:\\"].contains(&mount.as_str()).then(|| Disk {
                            name: mount[..2].to_string(),
                            free: d.available_space(),
                            total: d.total_space(),
                        })
                    })
                    .collect(),
                down: (rx as f64 / secs) as u64,
                up: (tx as f64 / secs) as u64,
            };
            let _ = app.emit("system", &stats);
        }
    });
}

/// GPU load from the same performance counter Task Manager uses.
mod gpu {
    use windows::Win32::System::Performance::{
        PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
        PdhAddEnglishCounterW, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    };
    use windows::core::{PCWSTR, w};

    type Item = PDH_FMT_COUNTERVALUE_ITEM_W;

    pub struct Gpu {
        query: PDH_HQUERY,
        counter: PDH_HCOUNTER,
    }

    impl Gpu {
        pub fn new() -> Option<Self> {
            unsafe {
                let mut query = PDH_HQUERY::default();
                if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                    return None;
                }
                let mut counter = PDH_HCOUNTER::default();
                let path = w!("\\GPU Engine(*engtype_3D)\\Utilization Percentage");
                if PdhAddEnglishCounterW(query, path, 0, &mut counter) != 0 {
                    return None;
                }
                PdhCollectQueryData(query);
                Some(Self { query, counter })
            }
        }

        pub fn usage(&mut self) -> f64 {
            unsafe {
                if PdhCollectQueryData(self.query) != 0 {
                    return 0.0;
                }
                let (mut size, mut count) = (0u32, 0u32);
                let _ = PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut size,
                    &mut count,
                    None,
                );
                if size == 0 {
                    return 0.0;
                }
                let n = size as usize / std::mem::size_of::<Item>() + 1;
                let mut buf: Vec<Item> = vec![std::mem::zeroed(); n];
                if PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut size,
                    &mut count,
                    Some(buf.as_mut_ptr()),
                ) != 0
                {
                    return 0.0;
                }
                buf[..count as usize]
                    .iter()
                    .map(|i| i.FmtValue.Anonymous.doubleValue)
                    .sum::<f64>()
                    .min(100.0)
            }
        }
    }
}
