use serde_json::{Value, json};

use crate::common::{OVERRUN, PlanError, Step, block_step, cylinder_step, integer, number, round};

#[derive(Debug, Clone, PartialEq)]
pub struct LedRailRequest {
    pub length_mm: f64,
    pub strip_width_mm: f64,
    pub wall_mm: f64,
    pub clip_height_mm: f64,
    pub clip_count: u32,
}

pub fn request(params: &Value) -> Result<LedRailRequest, PlanError> {
    let length_mm = number(params, "length_mm", 120.0, (40.0, 300.0))?;
    let strip_width_mm = number(params, "strip_width_mm", 10.0, (5.0, 22.0))?;
    let wall_mm = number(params, "wall_mm", 2.0, (1.2, 4.0))?;
    let clip_height_mm = number(params, "clip_height_mm", 6.0, (4.0, 15.0))?;
    let clip_count = integer(params, "clip_count", 3, (2, 8))?;

    Ok(LedRailRequest {
        length_mm,
        strip_width_mm,
        wall_mm,
        clip_height_mm,
        clip_count,
    })
}

pub fn steps(r: &LedRailRequest, x0: f64) -> Vec<Step> {
    let total_w = r.strip_width_mm + 2.0 * r.wall_mm;
    let base_h = r.wall_mm;
    let mut out = vec![
        // Base bar
        block_step(
            0,
            true,
            "LED Clip Rail",
            [x0, 0.0, 0.0],
            [x0 + r.length_mm, total_w, base_h],
            "new",
        ),
        // Front side wall
        block_step(
            0,
            false,
            "",
            [x0, 0.0, base_h - 0.1],
            [x0 + r.length_mm, r.wall_mm, base_h + r.clip_height_mm],
            "join",
        ),
        // Rear side wall
        block_step(
            0,
            false,
            "",
            [x0, total_w - r.wall_mm, base_h - 0.1],
            [x0 + r.length_mm, total_w, base_h + r.clip_height_mm],
            "join",
        ),
    ];

    let tab_len = 8.0_f64.min(r.length_mm / (f64::from(r.clip_count) * 2.5));
    let lip = 1.2_f64.min(r.strip_width_mm * 0.2);
    for i in 0..r.clip_count {
        let tx = x0
            + (r.length_mm - tab_len)
                * ((f64::from(i) + 0.5) / f64::from(r.clip_count));
        // Retention lips on both walls
        out.push(block_step(
            0,
            false,
            "",
            [tx, r.wall_mm - 0.1, base_h + r.clip_height_mm - 1.5],
            [tx + tab_len, r.wall_mm + lip, base_h + r.clip_height_mm],
            "join",
        ));
        out.push(block_step(
            0,
            false,
            "",
            [tx, total_w - r.wall_mm - lip, base_h + r.clip_height_mm - 1.5],
            [tx + tab_len, total_w - r.wall_mm + 0.1, base_h + r.clip_height_mm],
            "join",
        ));
    }

    // Two mounting holes near ends
    for mx in [x0 + 10.0, x0 + r.length_mm - 10.0] {
        out.push(cylinder_step(
            0,
            [mx, total_w / 2.0, -OVERRUN],
            3.4,
            base_h + 2.0 * OVERRUN,
            "cut",
        ));
    }

    out
}

pub fn reply(r: &LedRailRequest, name: &str) -> Value {
    json!({
        "body": name,
        "length_mm": round(r.length_mm),
        "strip_width_mm": round(r.strip_width_mm),
        "clip_count": r.clip_count,
    })
}
