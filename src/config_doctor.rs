use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{display_control, hw_sensors, native, sensors};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigFinding {
    pub id: String,
    pub category: String,     // "memory" | "display" | "gpu" | "power"
    pub status: &'static str, // "ok" | "warn" | "info"
    pub title: String,
    pub current: String,
    pub expected: String,
    pub detail: String,
    pub recommendation: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigDoctorReport {
    pub checked_at_ms: u64,
    pub issue_count: usize,
    pub summary: String,
    pub findings: Vec<ConfigFinding>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PhysicalMemoryRow {
    configured_clock_speed: Option<u32>,
    speed: Option<u32>,
    #[serde(rename = "SMBIOSMemoryType")]
    smbios_memory_type: Option<u32>,
}

fn query_physical_memory() -> Vec<(u32, u32, u32)> {
    let Ok(conn) = wmi::WMIConnection::new() else {
        return Vec::new();
    };
    let Ok(rows) = conn.raw_query::<PhysicalMemoryRow>(
        "SELECT ConfiguredClockSpeed, Speed, SMBIOSMemoryType FROM Win32_PhysicalMemory",
    ) else {
        return Vec::new();
    };
    rows.into_iter()
        .filter_map(|r| {
            let cfg = r.configured_clock_speed.unwrap_or(0);
            let rated = r.speed.unwrap_or(0);
            let mem_type = r.smbios_memory_type.unwrap_or(0);
            (cfg > 0 || rated > 0).then_some((cfg, rated, mem_type))
        })
        .collect()
}

/// Evaluates `(configured_mhz, rated_mhz, smbios_memory_type)` tuples across installed DIMMs.
pub fn evaluate_ram_speed(sticks: &[(u32, u32, u32)]) -> ConfigFinding {
    if sticks.is_empty() {
        return ConfigFinding {
            id: "ram-xmp".into(),
            category: "memory".into(),
            status: "info",
            title: "Memory Speed / XMP / EXPO".into(),
            current: "Unavailable".into(),
            expected: "SMBIOS clock data".into(),
            detail: "Windows WMI did not report ConfiguredClockSpeed or Speed for installed DIMMs."
                .into(),
            recommendation: "Verify RAM speed manually in Task Manager → Performance → Memory."
                .into(),
        };
    }

    let valid_cfg: Vec<u32> = sticks
        .iter()
        .filter_map(|&(c, _, _)| (c > 0).then_some(c))
        .collect();
    let valid_rated: Vec<u32> = sticks
        .iter()
        .filter_map(|&(_, r, _)| (r > 0).then_some(r))
        .collect();
    let min_cfg = valid_cfg.iter().copied().min().unwrap_or(0);
    let max_rated = valid_rated.iter().copied().max().unwrap_or(0);
    let has_ddr4 = sticks.iter().any(|&(_, _, t)| t == 26);
    let has_ddr5 = sticks.iter().any(|&(_, _, t)| t == 34);
    let gen_label = if has_ddr5 {
        "DDR5"
    } else if has_ddr4 {
        "DDR4"
    } else {
        "DDR"
    };

    // Flag if configured MT/s is materially below SMBIOS rated speed, OR stuck at base JEDEC
    // on DDR4 (<= 2400) / DDR5 (<= 4800) when rated speed is higher or unstated.
    let below_rated = min_cfg > 0 && max_rated > 0 && min_cfg + 150 < max_rated;
    let jedec_ddr4 =
        has_ddr4 && min_cfg > 0 && min_cfg <= 2400 && (max_rated >= 2933 || max_rated == 0);
    let jedec_ddr5 =
        has_ddr5 && min_cfg > 0 && min_cfg <= 4800 && (max_rated >= 5400 || max_rated == 0);

    if below_rated || jedec_ddr4 || jedec_ddr5 {
        ConfigFinding {
            id: "ram-xmp".into(),
            category: "memory".into(),
            status: "warn",
            title: format!("{gen_label} Memory Running Below Rated XMP / EXPO Speed"),
            current: format!("{min_cfg} MT/s configured"),
            expected: if max_rated > 0 {
                format!("{max_rated} MT/s rated")
            } else {
                "XMP / EXPO / DOCP profile enabled".into()
            },
            detail: format!(
                "{} DIMM(s) detected running at {min_cfg} MT/s (max reported speed {max_rated} MT/s).",
                sticks.len()
            ),
            recommendation: "Reboot into BIOS/UEFI and enable XMP, EXPO, or DOCP memory profile."
                .into(),
        }
    } else {
        let shown = if min_cfg > 0 { min_cfg } else { max_rated };
        ConfigFinding {
            id: "ram-xmp".into(),
            category: "memory".into(),
            status: "ok",
            title: format!("{gen_label} Memory Clock"),
            current: format!("{shown} MT/s"),
            expected: if max_rated > 0 {
                format!("{max_rated} MT/s")
            } else {
                "Matches rated clock".into()
            },
            detail: format!(
                "{} DIMM(s) operating at {shown} MT/s without detected JEDEC fallback.",
                sticks.len()
            ),
            recommendation: "No action needed.".into(),
        }
    }
}

/// Evaluates `(display_label, current_hz, max_supported_hz)` entries.
pub fn evaluate_display_refresh(displays: &[(String, u32, u32)]) -> Vec<ConfigFinding> {
    if displays.is_empty() {
        return vec![ConfigFinding {
            id: "display-refresh".into(),
            category: "display".into(),
            status: "info",
            title: "Monitor Refresh Rate".into(),
            current: "Unavailable".into(),
            expected: "Active display mode".into(),
            detail: "No active displays returned refresh rate options.".into(),
            recommendation: "Open Display & Monitors to inspect monitor modes.".into(),
        }];
    }

    let mut warnings = Vec::new();
    for (idx, (label, cur, max_hz)) in displays.iter().enumerate() {
        if *cur > 0 && *cur <= 60 && *max_hz >= 90 {
            warnings.push(ConfigFinding {
                id: format!("display-refresh-{idx}"),
                category: "display".into(),
                status: "warn",
                title: format!("{label} Reset to {cur} Hz"),
                current: format!("{cur} Hz"),
                expected: format!("{max_hz} Hz supported"),
                detail: format!(
                    "{label} is currently set to {cur} Hz at the active resolution even though the panel/GPU advertises {max_hz} Hz."
                ),
                recommendation: "Switch to Display & Monitors in CoreWatch (or Windows Advanced Display Settings) to restore the native refresh rate.".into(),
            });
        }
    }

    if !warnings.is_empty() {
        return warnings;
    }

    let summary_cur = displays
        .iter()
        .map(|(l, cur, _)| format!("{l}: {cur} Hz"))
        .collect::<Vec<_>>()
        .join(" · ");
    let summary_max = displays
        .iter()
        .map(|(_, _, m)| format!("{m} Hz"))
        .collect::<Vec<_>>()
        .join(" · ");

    vec![ConfigFinding {
        id: "display-refresh".into(),
        category: "display".into(),
        status: "ok",
        title: "Monitor Refresh Rates".into(),
        current: summary_cur,
        expected: summary_max,
        detail: "All active monitors are running above 60 Hz or at their highest supported refresh rate."
            .into(),
        recommendation: "No action needed.".into(),
    }]
}

/// Evaluates NVIDIA NVML PCIe link width & BAR1 size (Resizable BAR), or reports Unavailable honestly.
pub fn evaluate_gpu_pcie(info: Option<&sensors::GpuPcieInfo>) -> Vec<ConfigFinding> {
    let Some(gpu) = info else {
        return vec![ConfigFinding {
            id: "gpu-pcie-rebar".into(),
            category: "gpu".into(),
            status: "info",
            title: "GPU PCIe Link & Resizable BAR".into(),
            current: "Unavailable (non-NVIDIA or NVML absent)".into(),
            expected: "Full link width & ReBAR".into(),
            detail: "Direct PCIe width & BAR1 aperture inspection currently requires NVIDIA NVML."
                .into(),
            recommendation:
                "Verify Smart Access Memory / Resizable BAR in AMD Adrenalin, Intel Arc Control, or motherboard BIOS."
                    .into(),
        }];
    };

    let gpu_label = gpu.gpu_name.as_deref().unwrap_or("NVIDIA GPU");
    let mut out = Vec::new();

    // 1. PCIe link width (warn only on width mismatch, since PCIe Gen can legitimately downclock at idle)
    match (gpu.curr_width, gpu.max_width) {
        (Some(cur_w), Some(max_w)) => {
            let gen_note = match (gpu.curr_gen, gpu.max_gen) {
                (Some(cg), Some(mg)) => {
                    format!(" · PCIe Gen {cg} (max Gen {mg}, power saving may drop Gen at idle)")
                }
                _ => String::new(),
            };
            if cur_w < max_w {
                out.push(ConfigFinding {
                    id: "gpu-pcie-width".into(),
                    category: "gpu".into(),
                    status: "warn",
                    title: format!("{gpu_label}: PCIe Link Width Reduced"),
                    current: format!("x{cur_w}{gen_note}"),
                    expected: format!("x{max_w}"),
                    detail: format!(
                        "GPU link is running at x{cur_w} lanes instead of x{max_w} lanes, which can bottleneck frame pacing and DirectStorage transfers."
                    ),
                    recommendation:
                        "Check physical top PCIe x16 slot seating, chipset/M.2 lane sharing rules in motherboard manual, and PCIe ASPM BIOS settings."
                            .into(),
                });
            } else {
                out.push(ConfigFinding {
                    id: "gpu-pcie-width".into(),
                    category: "gpu".into(),
                    status: "ok",
                    title: format!("{gpu_label}: PCIe Link Width"),
                    current: format!("x{cur_w}{gen_note}"),
                    expected: format!("x{max_w}"),
                    detail: format!("GPU is using the full x{max_w} lane allocation."),
                    recommendation: "No action needed.".into(),
                });
            }
        }
        _ => {
            out.push(ConfigFinding {
                id: "gpu-pcie-width".into(),
                category: "gpu".into(),
                status: "info",
                title: format!("{gpu_label}: PCIe Link Width"),
                current: "Unavailable".into(),
                expected: "Full link width".into(),
                detail: "NVML did not expose PCIe link width counters for this driver/GPU.".into(),
                recommendation: "No action required.".into(),
            });
        }
    }

    // 2. Resizable BAR / Above 4G Decoding via BAR1 vs total VRAM comparison
    match (gpu.bar1_total_bytes, gpu.vram_total_bytes) {
        (Some(bar1), Some(vram)) if vram >= 2 * 1024 * 1024 * 1024 => {
            let bar1_mib = bar1 / (1024 * 1024);
            let vram_gib = vram as f64 / (1024.0 * 1024.0 * 1024.0);
            if bar1 <= 512 * 1024 * 1024 {
                out.push(ConfigFinding {
                    id: "gpu-rebar".into(),
                    category: "gpu".into(),
                    status: "warn",
                    title: format!("{gpu_label}: Resizable BAR Appears Disabled"),
                    current: format!("{bar1_mib} MiB BAR1"),
                    expected: format!("~{vram_gib:.1} GiB BAR1 (ReBAR On)"),
                    detail: format!(
                        "GPU BAR1 aperture is capped at {bar1_mib} MiB instead of exposing full {vram_gib:.1} GiB VRAM."
                    ),
                    recommendation:
                        "Enable 'Above 4G Decoding' and 'Re-Size BAR Support' in BIOS/UEFI (requires CSM disabled / GPT boot)."
                            .into(),
                });
            } else {
                out.push(ConfigFinding {
                    id: "gpu-rebar".into(),
                    category: "gpu".into(),
                    status: "ok",
                    title: format!("{gpu_label}: Resizable BAR"),
                    current: format!("{:.1} GiB BAR1", bar1 as f64 / (1024.0 * 1024.0 * 1024.0)),
                    expected: "Full VRAM aperture".into(),
                    detail: "Large BAR1 memory window confirms Above 4G Decoding & Resizable BAR are active."
                        .into(),
                    recommendation: "No action needed.".into(),
                });
            }
        }
        _ => {
            out.push(ConfigFinding {
                id: "gpu-rebar".into(),
                category: "gpu".into(),
                status: "info",
                title: format!("{gpu_label}: Resizable BAR"),
                current: "Unavailable".into(),
                expected: "Driver BAR1 report".into(),
                detail: "NVML BAR1 memory info was unavailable on this driver.".into(),
                recommendation: "Check NVIDIA Control Panel → System Information → Resizable BAR."
                    .into(),
            });
        }
    }

    out
}

pub fn evaluate_power_and_hybrid(is_laptop: bool, plan_name: Option<&str>) -> ConfigFinding {
    let plan = plan_name.unwrap_or("Unknown").trim();
    let lower = plan.to_ascii_lowercase();
    let is_power_saver = lower.contains("power saver") || lower.contains("battery saver");

    if is_laptop {
        if is_power_saver {
            ConfigFinding {
                id: "power-hybrid".into(),
                category: "power".into(),
                status: "warn",
                title: "Laptop Running on Power Saver Plan".into(),
                current: plan.to_owned(),
                expected: "Balanced or High Performance (plugged in)".into(),
                detail: "Power Saver aggressively caps boost clocks and can force games onto integrated graphics on hybrid laptops."
                    .into(),
                recommendation: "Switch Windows power plan to Balanced/Performance or enable a Gaming Game Profile when plugged in."
                    .into(),
            }
        } else {
            ConfigFinding {
                id: "power-hybrid".into(),
                category: "power".into(),
                status: "ok",
                title: "Laptop Power & Hybrid Graphics Plan".into(),
                current: plan.to_owned(),
                expected: "Balanced / High Performance".into(),
                detail: "Active power plan allows full CPU/dGPU boost when AC power and OEM mode permit."
                    .into(),
                recommendation: "No action needed.".into(),
            }
        }
    } else if is_power_saver {
        ConfigFinding {
            id: "power-plan".into(),
            category: "power".into(),
            status: "warn",
            title: "Desktop Using Power Saver Plan".into(),
            current: plan.to_owned(),
            expected: "Balanced or High Performance".into(),
            detail: "Windows Power Saver restricts processor boost frequency and PCIe link state on desktops."
                .into(),
            recommendation: "Switch back to Balanced (recommended for Ryzen/Intel) or High Performance via Quick Controls."
                .into(),
        }
    } else {
        ConfigFinding {
            id: "power-plan".into(),
            category: "power".into(),
            status: "ok",
            title: "Windows Power Plan".into(),
            current: plan.to_owned(),
            expected: "Balanced / Performance".into(),
            detail: "Active desktop power scheme does not impose Power Saver clock caps.".into(),
            recommendation: "No action needed.".into(),
        }
    }
}

pub fn run_scan() -> ConfigDoctorReport {
    let mut findings = Vec::new();

    // 1. RAM XMP / EXPO speed
    let sticks = query_physical_memory();
    findings.push(evaluate_ram_speed(&sticks));

    // 2. Display refresh rate resets (60 Hz on >=90 Hz panels)
    let mut display_rows = Vec::new();
    for d in native::displays() {
        if let Ok(ch) = display_control::options(&d.id)
            && let Some(&max_hz) = ch.rates.iter().max()
        {
            let label = if d.name.trim().is_empty() {
                d.id.clone()
            } else {
                d.name.clone()
            };
            display_rows.push((label, ch.current_rate, max_hz));
        }
    }
    findings.extend(evaluate_display_refresh(&display_rows));

    // 3. GPU PCIe link width & Resizable BAR
    let gpu = sensors::nvml_gpu_pcie_info();
    findings.extend(evaluate_gpu_pcie(gpu.as_ref()));

    // 4. Laptop hybrid / active power plan
    let is_laptop = hw_sensors::is_laptop_chassis();
    let plan = native::power_plan();
    findings.push(evaluate_power_and_hybrid(is_laptop, plan.as_deref()));

    let issue_count = findings.iter().filter(|f| f.status == "warn").count();
    let summary = if issue_count == 0 {
        format!(
            "All {} hardware & configuration checks look clean.",
            findings.len()
        )
    } else {
        format!(
            "{issue_count} potential silent misconfiguration{} found across {} checks.",
            if issue_count == 1 { "" } else { "s" },
            findings.len()
        )
    };

    ConfigDoctorReport {
        checked_at_ms: now_ms(),
        issue_count,
        summary,
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ram_below_rated_triggers_warn() {
        let finding = evaluate_ram_speed(&[(2133, 3200, 26), (2133, 3200, 26)]);
        assert_eq!(finding.status, "warn");
        assert!(finding.current.contains("2133"));
        assert!(finding.expected.contains("3200"));
    }

    #[test]
    fn ram_at_rated_is_ok() {
        let finding = evaluate_ram_speed(&[(6000, 6000, 34), (6000, 6000, 34)]);
        assert_eq!(finding.status, "ok");
    }

    #[test]
    fn display_60hz_on_144hz_panel_warns() {
        let rows = vec![("LG UltraGear".to_owned(), 60, 144)];
        let findings = evaluate_display_refresh(&rows);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].status, "warn");
        assert!(findings[0].expected.contains("144 Hz"));
    }

    #[test]
    fn gpu_pcie_width_mismatch_and_256mb_bar1_warn() {
        let info = sensors::GpuPcieInfo {
            gpu_name: Some("RTX 4080".into()),
            curr_gen: Some(4),
            max_gen: Some(4),
            curr_width: Some(8),
            max_width: Some(16),
            vram_total_bytes: Some(16 * 1024 * 1024 * 1024),
            bar1_total_bytes: Some(256 * 1024 * 1024),
        };
        let findings = evaluate_gpu_pcie(Some(&info));
        assert_eq!(findings.len(), 2);
        assert_eq!(findings[0].status, "warn");
        assert!(findings[0].current.contains("x8"));
        assert_eq!(findings[1].status, "warn");
        assert!(findings[1].current.contains("256 MiB"));
    }

    #[test]
    fn gpu_rebar_enabled_full_width_ok() {
        let info = sensors::GpuPcieInfo {
            gpu_name: Some("RTX 4080".into()),
            curr_gen: Some(4),
            max_gen: Some(4),
            curr_width: Some(16),
            max_width: Some(16),
            vram_total_bytes: Some(16 * 1024 * 1024 * 1024),
            bar1_total_bytes: Some(16 * 1024 * 1024 * 1024),
        };
        let findings = evaluate_gpu_pcie(Some(&info));
        assert!(findings.iter().all(|f| f.status == "ok"));
    }
}
