use super::SensorReading;

#[derive(Default, Debug)]
pub struct MahmSnapshot {
    pub gpu_temp_c: Option<f32>,
    pub gpu_usage_percent: Option<f32>,
    pub gpu_vram_used_mb: Option<f32>,
    pub gpu_clock_mhz: Option<f32>,
    pub gpu_power_w: Option<f32>,
    pub gpu_fan_percent: Option<f32>,
    pub gpu_fan_rpm: Option<f32>,
    pub cpu_temp_c: Option<f32>,
    pub cpu_clock_mhz: Option<f32>,
    pub cpu_power_w: Option<f32>,
    pub fps: Option<f32>,
    pub readings: Vec<SensorReading>,
}

#[cfg(windows)]
pub fn read_mahm_snapshot() -> Option<MahmSnapshot> {
    use core::ffi::c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenFileMappingA(
            dw_desired_access: u32,
            b_inherit_handle: i32,
            lp_name: *const u8,
        ) -> *mut c_void;
        fn MapViewOfFile(
            h_file_mapping_object: *mut c_void,
            dw_desired_access: u32,
            dw_file_offset_high: u32,
            dw_file_offset_low: u32,
            dw_number_of_bytes_to_map: usize,
        ) -> *mut c_void;
        fn UnmapViewOfFile(lp_base_address: *const c_void) -> i32;
        fn CloseHandle(h_object: *mut c_void) -> i32;
    }

    const FILE_MAP_READ: u32 = 0x0004;
    const SIG_MAHM_BE: u32 = 0x4D41_484D;
    const SIG_MAHM_LE: u32 = 0x4D48_414D;
    const MAX_PATH_LEN: usize = 260;

    unsafe {
        let handle = OpenFileMappingA(FILE_MAP_READ, 0, b"MAHMSharedMemory\0".as_ptr());
        if handle.is_null() {
            return None;
        }

        let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, 0);
        if view.is_null() {
            let _ = CloseHandle(handle);
            return None;
        }

        let base = view as *const u8;
        let result = parse_mahm_bytes(base, SIG_MAHM_BE, SIG_MAHM_LE, MAX_PATH_LEN);

        let _ = UnmapViewOfFile(view as *const c_void);
        let _ = CloseHandle(handle);
        result
    }
}

#[cfg(windows)]
unsafe fn parse_mahm_bytes(
    base: *const u8,
    sig_be: u32,
    sig_le: u32,
    max_path: usize,
) -> Option<MahmSnapshot> {
    let sig = (base as *const u32).read_unaligned();
    if sig != sig_be && sig != sig_le {
        return None;
    }

    let header_size = (base.add(8) as *const u32).read_unaligned() as usize;
    let num_entries = (base.add(12) as *const u32).read_unaligned() as usize;
    let entry_size = (base.add(16) as *const u32).read_unaligned() as usize;

    if header_size < 24 || entry_size < 1324 || num_entries == 0 || num_entries > 512 {
        return None;
    }

    let mut out = MahmSnapshot::default();

    for idx in 0..num_entries {
        let entry_ptr = base.add(header_size + idx * entry_size);
        let src_name = c_bytes_to_string(std::slice::from_raw_parts(entry_ptr, max_path));
        if src_name.is_empty() {
            continue;
        }
        let units = c_bytes_to_string(std::slice::from_raw_parts(
            entry_ptr.add(max_path),
            max_path,
        ));
        let data = (entry_ptr.add(1300) as *const f32).read_unaligned();
        let min_limit = (entry_ptr.add(1304) as *const f32).read_unaligned();
        let max_limit = (entry_ptr.add(1308) as *const f32).read_unaligned();
        let gpu_idx = (entry_ptr.add(1316) as *const u32).read_unaligned();

        if !data.is_finite() || data.abs() > 1.0e20 {
            continue;
        }

        let lower = src_name.to_ascii_lowercase();
        let is_primary_or_global = gpu_idx == 0 || gpu_idx == 0xFFFF_FFFF;

        if is_primary_or_global {
            match lower.as_str() {
                "gpu temperature" | "gpu1 temperature" => {
                    if out.gpu_temp_c.is_none() {
                        out.gpu_temp_c = Some(data);
                    }
                }
                "gpu usage" | "gpu1 usage" => {
                    if out.gpu_usage_percent.is_none() {
                        out.gpu_usage_percent = Some(data);
                    }
                }
                "memory usage" | "gpu1 memory usage" => {
                    if out.gpu_vram_used_mb.is_none() {
                        out.gpu_vram_used_mb = Some(data);
                    }
                }
                "core clock" | "gpu1 core clock" => {
                    if out.gpu_clock_mhz.is_none() {
                        out.gpu_clock_mhz = Some(data);
                    }
                }
                "gpu power" | "gpu1 power" | "power" => {
                    if units.eq_ignore_ascii_case("w") && out.gpu_power_w.is_none() {
                        out.gpu_power_w = Some(data);
                    }
                }
                "fan speed" | "gpu1 fan speed" => {
                    if out.gpu_fan_percent.is_none() {
                        out.gpu_fan_percent = Some(data);
                    }
                }
                "fan tachometer" | "gpu1 fan tachometer" => {
                    if out.gpu_fan_rpm.is_none() {
                        out.gpu_fan_rpm = Some(data);
                    }
                }
                "cpu temperature" => {
                    if out.cpu_temp_c.is_none() {
                        out.cpu_temp_c = Some(data);
                    }
                }
                "cpu clock" => {
                    if out.cpu_clock_mhz.is_none() {
                        out.cpu_clock_mhz = Some(data);
                    }
                }
                "cpu power" => {
                    if out.cpu_power_w.is_none() {
                        out.cpu_power_w = Some(data);
                    }
                }
                "framerate" => {
                    if out.fps.is_none() {
                        out.fps = Some(data);
                    }
                }
                _ => {}
            }
        }

        let category = if lower.contains("cpu") {
            "CPU"
        } else if lower.contains("frame") {
            "Framerate"
        } else if lower.contains("ram") || lower.contains("commit") {
            "Memory"
        } else {
            "GPU"
        };

        let slug: String = lower
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();

        out.readings.push(SensorReading {
            id: format!("mahm.{idx}.{slug}"),
            label: src_name,
            category: category.to_string(),
            value: data,
            unit: normalize_unit(&units),
            min: if min_limit.is_finite() {
                Some(min_limit)
            } else {
                None
            },
            max: if max_limit.is_finite() && max_limit > min_limit {
                Some(max_limit)
            } else {
                None
            },
            source: "MSI Afterburner".to_string(),
        });
    }

    if out.readings.is_empty() {
        None
    } else {
        Some(out)
    }
}

#[cfg(windows)]
fn c_bytes_to_string(buf: &[u8]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    buf[..end]
        .iter()
        .map(|&b| if b == 0xB0 { '°' } else { b as char })
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(windows)]
fn normalize_unit(u: &str) -> String {
    if u == "C" {
        "°C".to_string()
    } else {
        u.to_string()
    }
}

#[cfg(not(windows))]
pub fn read_mahm_snapshot() -> Option<MahmSnapshot> {
    None
}
