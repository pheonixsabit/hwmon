use super::{HardwareSnapshot, ProcessUsage, SensorReading};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use sysinfo::{Networks, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Clone, Debug)]
struct GpuAdapterInfo {
    name: String,
    vram_total_mb: f32,
    luid_low: u32,
    luid_high: i32,
}

#[cfg(windows)]
mod win_ffi {
    use core::ffi::c_void;

    pub const ERROR_SUCCESS: u32 = 0;
    pub const PDH_MORE_DATA: u32 = 0x8000_07D2;
    pub const PDH_FMT_DOUBLE: u32 = 0x0000_0200;
    pub const PDH_FMT_LARGE: u32 = 0x0000_0400;
    pub const DXGI_ADAPTER_FLAG_SOFTWARE: u32 = 2;

    #[repr(C)]
    pub struct Guid {
        pub data1: u32,
        pub data2: u16,
        pub data3: u16,
        pub data4: [u8; 8],
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    pub struct Luid {
        pub low_part: u32,
        pub high_part: i32,
    }

    #[repr(C)]
    pub struct DxgiAdapterDesc1 {
        pub description: [u16; 128],
        pub vendor_id: u32,
        pub device_id: u32,
        pub sub_sys_id: u32,
        pub revision: u32,
        pub dedicated_video_memory: usize,
        pub dedicated_system_memory: usize,
        pub shared_system_memory: usize,
        pub adapter_luid: Luid,
        pub flags: u32,
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    pub union PdhValueUnion {
        pub double_value: f64,
        pub large_value: i64,
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    pub struct PdhFmtCounterValue {
        pub c_status: u32,
        pub value: PdhValueUnion,
    }

    #[repr(C)]
    pub struct PdhFmtCounterValueItemW {
        pub sz_name: *mut u16,
        pub fmt_value: PdhFmtCounterValue,
    }

    #[link(name = "dxgi")]
    extern "system" {
        pub fn CreateDXGIFactory1(riid: *const Guid, pp_factory: *mut *mut c_void) -> i32;
    }

    #[link(name = "pdh")]
    extern "system" {
        pub fn PdhOpenQueryW(
            sz_data_source: *const u16,
            dw_user_data: usize,
            ph_query: *mut isize,
        ) -> u32;
        pub fn PdhAddEnglishCounterW(
            h_query: isize,
            sz_full_counter_path: *const u16,
            dw_user_data: usize,
            ph_counter: *mut isize,
        ) -> u32;
        pub fn PdhCollectQueryData(h_query: isize) -> u32;
        pub fn PdhGetFormattedCounterValue(
            h_counter: isize,
            dw_format: u32,
            lpdw_type: *mut u32,
            p_value: *mut PdhFmtCounterValue,
        ) -> u32;
        pub fn PdhGetFormattedCounterArrayW(
            h_counter: isize,
            dw_format: u32,
            lpdw_buffer_size: *mut u32,
            lpdw_item_count: *mut u32,
            item_buffer: *mut PdhFmtCounterValueItemW,
        ) -> u32;
        pub fn PdhCloseQuery(h_query: isize) -> u32;
    }
}

#[cfg(windows)]
struct PdhCounters {
    query: isize,
    gpu_engine_counter: isize,
    gpu_mem_counter: isize,
    disk_read_counter: isize,
    disk_write_counter: isize,
}

#[cfg(windows)]
impl Drop for PdhCounters {
    fn drop(&mut self) {
        if self.query != 0 {
            unsafe {
                let _ = win_ffi::PdhCloseQuery(self.query);
            }
        }
    }
}

pub struct NativeWinCollector {
    sys: System,
    networks: Networks,
    last_net_instant: Instant,
    last_proc_instant: Option<Instant>,
    cached_top_cpu: Vec<ProcessUsage>,
    cached_top_mem: Vec<ProcessUsage>,
    gpu_info: GpuAdapterInfo,
    #[cfg(windows)]
    pdh: Option<PdhCounters>,
}

impl NativeWinCollector {
    pub fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_all();
        sys.refresh_memory();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::new().with_cpu().with_memory(),
        );

        let networks = Networks::new_with_refreshed_list();
        let gpu_info = detect_primary_gpu();
        #[cfg(windows)]
        let pdh = init_pdh_counters();

        Self {
            sys,
            networks,
            last_net_instant: Instant::now(),
            last_proc_instant: None,
            cached_top_cpu: Vec::new(),
            cached_top_mem: Vec::new(),
            gpu_info,
            #[cfg(windows)]
            pdh,
        }
    }

    pub fn collect(&mut self, timestamp_ms: u64) -> HardwareSnapshot {
        self.sys.refresh_cpu_all();
        self.sys.refresh_memory();

        let elapsed = self
            .last_net_instant
            .elapsed()
            .as_secs_f64()
            .max(0.15);
        self.networks.refresh();
        self.last_net_instant = Instant::now();

        let mut net_rx_bytes: u64 = 0;
        let mut net_tx_bytes: u64 = 0;
        for (_iface, data) in &self.networks {
            net_rx_bytes = net_rx_bytes.saturating_add(data.received());
            net_tx_bytes = net_tx_bytes.saturating_add(data.transmitted());
        }
        let net_down_bps = (net_rx_bytes as f64) / elapsed;
        let net_up_bps = (net_tx_bytes as f64) / elapsed;

        let cpus = self.sys.cpus();
        let cpu_name = cpus
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "x86_64 Processor".to_string());

        let cpu_usage_percent = self.sys.global_cpu_usage().clamp(0.0, 100.0);
        let cpu_core_usages: Vec<f32> = cpus
            .iter()
            .map(|c| c.cpu_usage().clamp(0.0, 100.0))
            .collect();

        let cpu_frequency_mhz = if !cpus.is_empty() {
            let sum: u64 = cpus.iter().map(|c| c.frequency()).sum();
            sum / (cpus.len() as u64)
        } else {
            0
        };

        let gib = 1024.0 * 1024.0 * 1024.0;
        let ram_used_gb = (self.sys.used_memory() as f64 / gib) as f32;
        let ram_total_gb = (self.sys.total_memory() as f64 / gib).max(0.1) as f32;
        let ram_usage_percent = ((ram_used_gb / ram_total_gb) * 100.0).clamp(0.0, 100.0);
        let swap_used_gb = (self.sys.used_swap() as f64 / gib) as f32;
        let swap_total_gb = (self.sys.total_swap() as f64 / gib) as f32;

        #[cfg(windows)]
        let (gpu_usage_percent, gpu_vram_used_mb, disk_read_bps, disk_write_bps) =
            if let Some(ref pdh) = self.pdh {
                sample_pdh(pdh, &self.gpu_info)
            } else {
                (0.0, 0.0, 0.0, 0.0)
            };

        #[cfg(not(windows))]
        let (gpu_usage_percent, gpu_vram_used_mb, disk_read_bps, disk_write_bps) =
            (0.0, 0.0, 0.0, 0.0);

        let mut extra_sensors = Vec::with_capacity(cpu_core_usages.len() + 2);
        for (idx, usage) in cpu_core_usages.iter().enumerate() {
            extra_sensors.push(SensorReading {
                id: format!("native.cpu.thread.{idx}"),
                label: format!("CPU thread {}", idx + 1),
                category: "CPU Threads".to_string(),
                value: *usage,
                unit: "%".to_string(),
                min: Some(0.0),
                max: Some(100.0),
                source: "Windows Native".to_string(),
            });
        }
        if swap_total_gb > 0.0 {
            extra_sensors.push(SensorReading {
                id: "native.memory.swap_used_gb".to_string(),
                label: "Swap memory used".to_string(),
                category: "Memory".to_string(),
                value: swap_used_gb,
                unit: "GiB".to_string(),
                min: Some(0.0),
                max: Some(swap_total_gb),
                source: "Windows Native".to_string(),
            });
        }

        let logical_cpus = (cpus.len().max(1)) as f32;
        let should_refresh_procs = self
            .last_proc_instant
            .map(|t| t.elapsed() >= Duration::from_millis(1800))
            .unwrap_or(true);
        if should_refresh_procs {
            self.sys.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::new().with_cpu().with_memory(),
            );
            let (top_cpu, top_mem) = compute_top_processes(&self.sys, logical_cpus);
            self.cached_top_cpu = top_cpu;
            self.cached_top_mem = top_mem;
            self.last_proc_instant = Some(Instant::now());
        }

        HardwareSnapshot {
            timestamp_ms,
            cpu_name,
            cpu_usage_percent,
            cpu_frequency_mhz,
            cpu_core_usages,
            cpu_temp_c: None,
            cpu_power_w: None,
            gpu_name: self.gpu_info.name.clone(),
            gpu_usage_percent,
            gpu_vram_used_mb,
            gpu_vram_total_mb: self.gpu_info.vram_total_mb,
            gpu_temp_c: None,
            gpu_clock_mhz: None,
            gpu_power_w: None,
            gpu_fan_percent: None,
            gpu_fan_rpm: None,
            fps: None,
            ram_used_gb,
            ram_total_gb,
            ram_usage_percent,
            swap_used_gb,
            swap_total_gb,
            net_down_bps,
            net_up_bps,
            disk_read_bps,
            disk_write_bps,
            active_sources: vec!["Windows Native / PDH".to_string()],
            extra_sensors,
            top_cpu_processes: self.cached_top_cpu.clone(),
            top_mem_processes: self.cached_top_mem.clone(),
        }
    }
}

fn compute_top_processes(sys: &System, logical_cpus: f32) -> (Vec<ProcessUsage>, Vec<ProcessUsage>) {
    let mut grouped: HashMap<String, ProcessUsage> = HashMap::new();

    for (pid, proc_) in sys.processes() {
        let raw_pid = pid.as_u32();
        if raw_pid == 0 {
            continue;
        }
        let raw_name = proc_.name().to_string_lossy();
        let trimmed = raw_name.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("System Idle Process")
            || trimmed.eq_ignore_ascii_case("Idle")
            || trimmed.eq_ignore_ascii_case("Memory Compression")
        {
            continue;
        }

        let display_name = trimmed
            .strip_suffix(".exe")
            .or_else(|| trimmed.strip_suffix(".EXE"))
            .unwrap_or(trimmed)
            .to_string();
        let key = display_name.to_ascii_lowercase();

        let cpu_pct = (proc_.cpu_usage() / logical_cpus).clamp(0.0, 100.0);
        let mem_mb = (proc_.memory() as f64 / (1024.0 * 1024.0)) as f32;

        grouped
            .entry(key)
            .and_modify(|e| {
                e.count += 1;
                e.cpu_percent = (e.cpu_percent + cpu_pct).clamp(0.0, 100.0);
                e.memory_mb += mem_mb;
            })
            .or_insert(ProcessUsage {
                name: display_name,
                count: 1,
                cpu_percent: cpu_pct,
                memory_mb: mem_mb,
            });
    }

    let mut by_cpu: Vec<ProcessUsage> = grouped.values().cloned().collect();
    by_cpu.sort_by(|a, b| {
        b.cpu_percent
            .partial_cmp(&a.cpu_percent)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                b.memory_mb
                    .partial_cmp(&a.memory_mb)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    by_cpu.truncate(3);

    let mut by_mem: Vec<ProcessUsage> = grouped.into_values().collect();
    by_mem.sort_by(|a, b| {
        b.memory_mb
            .partial_cmp(&a.memory_mb)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    by_mem.truncate(3);

    (by_cpu, by_mem)
}

#[cfg(windows)]
fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn wide_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

#[cfg(windows)]
unsafe fn wide_ptr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 && len < 1024 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(ptr, len);
    String::from_utf16_lossy(slice)
}

#[cfg(windows)]
fn detect_primary_gpu() -> GpuAdapterInfo {
    use core::ffi::c_void;
    use win_ffi::{CreateDXGIFactory1, DxgiAdapterDesc1, Guid, DXGI_ADAPTER_FLAG_SOFTWARE};

    #[repr(C)]
    struct IDXGIFactory1Vtbl {
        base_methods: [*const c_void; 12],
        enum_adapters1: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32,
    }
    #[repr(C)]
    struct RawFactory {
        vtbl: *const IDXGIFactory1Vtbl,
    }

    #[repr(C)]
    struct IDXGIAdapter1Vtbl {
        query_interface: *const c_void,
        add_ref: *const c_void,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        middle_methods: [*const c_void; 7],
        get_desc1: unsafe extern "system" fn(*mut c_void, *mut DxgiAdapterDesc1) -> i32,
    }
    #[repr(C)]
    struct RawAdapter {
        vtbl: *const IDXGIAdapter1Vtbl,
    }

    let iid_factory1 = Guid {
        data1: 0x770aae78,
        data2: 0xf26f,
        data3: 0x4dba,
        data4: [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87],
    };

    unsafe {
        let mut factory_ptr: *mut c_void = std::ptr::null_mut();
        if CreateDXGIFactory1(&iid_factory1, &mut factory_ptr) < 0 || factory_ptr.is_null() {
            return GpuAdapterInfo {
                name: "Graphics Adapter".to_string(),
                vram_total_mb: 0.0,
                luid_low: 0,
                luid_high: 0,
            };
        }

        let raw_factory = factory_ptr as *mut RawFactory;
        let mut best: Option<GpuAdapterInfo> = None;

        for idx in 0..8u32 {
            let mut adapter_ptr: *mut c_void = std::ptr::null_mut();
            let hr = ((*(*raw_factory).vtbl).enum_adapters1)(factory_ptr, idx, &mut adapter_ptr);
            if hr < 0 || adapter_ptr.is_null() {
                break;
            }

            let raw_adapter = adapter_ptr as *mut RawAdapter;
            let mut desc: DxgiAdapterDesc1 = std::mem::zeroed();
            if ((*(*raw_adapter).vtbl).get_desc1)(adapter_ptr, &mut desc) >= 0 {
                let is_software = (desc.flags & DXGI_ADAPTER_FLAG_SOFTWARE) != 0;
                if !is_software {
                    let vram_mb = (desc.dedicated_video_memory as f64 / (1024.0 * 1024.0)) as f32;
                    let name = wide_to_string(&desc.description);
                    let replace = match &best {
                        None => true,
                        Some(prev) => vram_mb > prev.vram_total_mb,
                    };
                    if replace {
                        best = Some(GpuAdapterInfo {
                            name,
                            vram_total_mb: vram_mb,
                            luid_low: desc.adapter_luid.low_part,
                            luid_high: desc.adapter_luid.high_part,
                        });
                    }
                }
            }
            let _ = ((*(*raw_adapter).vtbl).release)(adapter_ptr);
        }

        let unk_vtbl = *(factory_ptr as *const *const unsafe extern "system" fn(*mut c_void) -> u32);
        let release_fn = *unk_vtbl.add(2);
        let _ = release_fn(factory_ptr);

        best.unwrap_or(GpuAdapterInfo {
            name: "Graphics Adapter".to_string(),
            vram_total_mb: 0.0,
            luid_low: 0,
            luid_high: 0,
        })
    }
}

#[cfg(not(windows))]
fn detect_primary_gpu() -> GpuAdapterInfo {
    GpuAdapterInfo {
        name: "Graphics Adapter".to_string(),
        vram_total_mb: 0.0,
        luid_low: 0,
        luid_high: 0,
    }
}

#[cfg(windows)]
fn init_pdh_counters() -> Option<PdhCounters> {
    use win_ffi::{PdhAddEnglishCounterW, PdhCollectQueryData, PdhOpenQueryW, ERROR_SUCCESS};

    unsafe {
        let mut query: isize = 0;
        if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != ERROR_SUCCESS || query == 0 {
            return None;
        }

        let mut gpu_engine_counter: isize = 0;
        let mut gpu_mem_counter: isize = 0;
        let mut disk_read_counter: isize = 0;
        let mut disk_write_counter: isize = 0;

        let p_gpu_eng = wide_null("\\GPU Engine(*)\\Utilization Percentage");
        let p_gpu_mem = wide_null("\\GPU Adapter Memory(*)\\Dedicated Usage");
        let p_disk_r = wide_null("\\PhysicalDisk(_Total)\\Disk Read Bytes/sec");
        let p_disk_w = wide_null("\\PhysicalDisk(_Total)\\Disk Write Bytes/sec");

        let _ = PdhAddEnglishCounterW(query, p_gpu_eng.as_ptr(), 0, &mut gpu_engine_counter);
        let _ = PdhAddEnglishCounterW(query, p_gpu_mem.as_ptr(), 0, &mut gpu_mem_counter);
        let _ = PdhAddEnglishCounterW(query, p_disk_r.as_ptr(), 0, &mut disk_read_counter);
        let _ = PdhAddEnglishCounterW(query, p_disk_w.as_ptr(), 0, &mut disk_write_counter);

        let _ = PdhCollectQueryData(query);

        Some(PdhCounters {
            query,
            gpu_engine_counter,
            gpu_mem_counter,
            disk_read_counter,
            disk_write_counter,
        })
    }
}

#[cfg(windows)]
fn sample_pdh(pdh: &PdhCounters, gpu: &GpuAdapterInfo) -> (f32, f32, f64, f64) {
    use win_ffi::{PdhCollectQueryData, ERROR_SUCCESS};

    unsafe {
        if PdhCollectQueryData(pdh.query) != ERROR_SUCCESS {
            return (0.0, 0.0, 0.0, 0.0);
        }

        let luid_tag = if gpu.luid_low != 0 || gpu.luid_high != 0 {
            Some(format!(
                "luid_0x{:08x}_0x{:08x}",
                gpu.luid_high as u32, gpu.luid_low
            ))
        } else {
            None
        };

        let gpu_usage = if pdh.gpu_engine_counter != 0 {
            read_gpu_engine_utilization(pdh.gpu_engine_counter, luid_tag.as_deref())
        } else {
            0.0
        };

        let vram_used_mb = if pdh.gpu_mem_counter != 0 {
            read_gpu_dedicated_memory_mb(pdh.gpu_mem_counter, luid_tag.as_deref())
        } else {
            0.0
        };

        let disk_read = read_single_double(pdh.disk_read_counter);
        let disk_write = read_single_double(pdh.disk_write_counter);

        (gpu_usage, vram_used_mb, disk_read, disk_write)
    }
}

#[cfg(windows)]
unsafe fn read_single_double(counter: isize) -> f64 {
    use win_ffi::{
        PdhFmtCounterValue, PdhGetFormattedCounterValue, ERROR_SUCCESS, PDH_FMT_DOUBLE,
    };

    if counter == 0 {
        return 0.0;
    }
    let mut val: PdhFmtCounterValue = std::mem::zeroed();
    let mut counter_type: u32 = 0;
    if PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, &mut counter_type, &mut val)
        == ERROR_SUCCESS
    {
        val.value.double_value.max(0.0)
    } else {
        0.0
    }
}

#[cfg(windows)]
unsafe fn read_gpu_engine_utilization(counter: isize, luid_filter: Option<&str>) -> f32 {
    use win_ffi::{
        PdhFmtCounterValueItemW, PdhGetFormattedCounterArrayW, ERROR_SUCCESS, PDH_FMT_DOUBLE,
        PDH_MORE_DATA,
    };

    let mut buf_size: u32 = 0;
    let mut item_count: u32 = 0;
    let status = PdhGetFormattedCounterArrayW(
        counter,
        PDH_FMT_DOUBLE,
        &mut buf_size,
        &mut item_count,
        std::ptr::null_mut(),
    );
    if status != PDH_MORE_DATA || buf_size == 0 || item_count == 0 {
        return 0.0;
    }

    let mut buffer = vec![0u64; ((buf_size as usize) + 7) / 8];
    let items_ptr = buffer.as_mut_ptr() as *mut PdhFmtCounterValueItemW;
    if PdhGetFormattedCounterArrayW(
        counter,
        PDH_FMT_DOUBLE,
        &mut buf_size,
        &mut item_count,
        items_ptr,
    ) != ERROR_SUCCESS
    {
        return 0.0;
    }

    let items = std::slice::from_raw_parts(items_ptr, item_count as usize);
    let mut sums_by_engtype: HashMap<String, f64> = HashMap::new();

    for item in items {
        let name = wide_ptr_to_string(item.sz_name).to_ascii_lowercase();
        if let Some(tag) = luid_filter {
            if !name.contains(tag) {
                continue;
            }
        }
        let val = item.fmt_value.value.double_value;
        if !val.is_finite() || val <= 0.0 {
            continue;
        }
        let eng_key = if let Some(idx) = name.find("engtype_") {
            name[idx..].to_string()
        } else {
            "other".to_string()
        };
        *sums_by_engtype.entry(eng_key).or_insert(0.0) += val;
    }

    let max_engine = sums_by_engtype
        .values()
        .copied()
        .fold(0.0f64, f64::max);
    (max_engine as f32).clamp(0.0, 100.0)
}

#[cfg(windows)]
unsafe fn read_gpu_dedicated_memory_mb(counter: isize, luid_filter: Option<&str>) -> f32 {
    use win_ffi::{
        PdhFmtCounterValueItemW, PdhGetFormattedCounterArrayW, ERROR_SUCCESS, PDH_FMT_LARGE,
        PDH_MORE_DATA,
    };

    let mut buf_size: u32 = 0;
    let mut item_count: u32 = 0;
    let status = PdhGetFormattedCounterArrayW(
        counter,
        PDH_FMT_LARGE,
        &mut buf_size,
        &mut item_count,
        std::ptr::null_mut(),
    );
    if status != PDH_MORE_DATA || buf_size == 0 || item_count == 0 {
        return 0.0;
    }

    let mut buffer = vec![0u64; ((buf_size as usize) + 7) / 8];
    let items_ptr = buffer.as_mut_ptr() as *mut PdhFmtCounterValueItemW;
    if PdhGetFormattedCounterArrayW(
        counter,
        PDH_FMT_LARGE,
        &mut buf_size,
        &mut item_count,
        items_ptr,
    ) != ERROR_SUCCESS
    {
        return 0.0;
    }

    let items = std::slice::from_raw_parts(items_ptr, item_count as usize);
    let mut matched_bytes: Option<i64> = None;
    let mut max_bytes: i64 = 0;

    for item in items {
        let name = wide_ptr_to_string(item.sz_name).to_ascii_lowercase();
        let bytes = item.fmt_value.value.large_value;
        if bytes > max_bytes {
            max_bytes = bytes;
        }
        if let Some(tag) = luid_filter {
            if name.contains(tag) {
                matched_bytes = Some(bytes);
                break;
            }
        }
    }

    let chosen = matched_bytes.unwrap_or(max_bytes).max(0);
    (chosen as f64 / (1024.0 * 1024.0)) as f32
}
