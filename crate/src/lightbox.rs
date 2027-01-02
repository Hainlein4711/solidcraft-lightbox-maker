use serde_json::{Value, json};

use crate::common::{
    NO_BODY, OVERRUN, PlanError, Step, block_step, choice, field, finish_sketch_step, number,
    round, selection_sketch, string_nonempty, string_opt, xy_sketch_step,
};

#[derive(Debug, Clone, PartialEq)]
pub struct TextLightboxRequest {
    pub lettering: String,
    pub font: String,
    pub font_size_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub depth_mm: f64,
    pub wall_mm: f64,
    pub back_mm: f64,
    pub face_mm: f64,
    pub corner_radius_mm: f64,
    pub cable_slot_mm: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShapeLightboxRequest {
    pub shape: String,
    pub size_mm: f64,
    pub depth_mm: f64,
    pub wall_mm: f64,
    pub back_mm: f64,
    pub face_mm: f64,
    pub cable_slot_mm: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SketchLightboxRequest {
    pub sketch: Value,
    pub profiles: Vec<u64>,
    pub depth_mm: f64,
    pub wall_mm: f64,
    pub back_mm: f64,
    pub face_mm: f64,
}

pub fn text_request(params: &Value) -> Result<TextLightboxRequest, PlanError> {
    let lettering = string_nonempty(params, "lettering", "GLOW", 32)?;
    let font = string_opt(params, "font", "", 128)?;
    let font_size_mm = number(params, "font_size_mm", 44.0, (14.0, 180.0))?;
    let width_mm = number(params, "width_mm", 180.0, (60.0, 420.0))?;
    let height_mm = number(params, "height_mm", 80.0, (40.0, 260.0))?;
    let depth_mm = number(params, "depth_mm", 32.0, (15.0, 80.0))?;
    let wall_mm = number(params, "wall_mm", 2.4, (1.6, 6.0))?;
    let back_mm = number(params, "back_mm", 2.0, (1.2, 5.0))?;
    let face_mm = number(params, "face_mm", 1.2, (0.8, 3.5))?;
    let corner_radius_mm = number(params, "corner_radius_mm", 10.0, (2.0, 36.0))?;
    let cable_slot_mm = number(params, "cable_slot_mm", 6.0, (0.0, 16.0))?;

    let min_side = width_mm.min(height_mm);
    if corner_radius_mm >= min_side * 0.48 {
        return Err(field(
            "corner_radius_mm",
            "must be less than half the shorter lightbox side",
        ));
    }
    if back_mm >= depth_mm - 5.0 {
        return Err(field(
            "back_mm",
            "backplate must leave at least 5 mm internal cavity depth",
        ));
    }
    if font_size_mm > height_mm - 2.0 * wall_mm - 6.0 {
        return Err(field(
            "font_size_mm",
            "lettering height must fit inside the faceplate",
        ));
    }

    Ok(TextLightboxRequest {
        lettering,
        font,
        font_size_mm,
        width_mm,
        height_mm,
        depth_mm,
        wall_mm,
        back_mm,
        face_mm,
        corner_radius_mm,
        cable_slot_mm,
    })
}

/// How far the faceplate stays inside the box's outline.
fn face_inset(r: &TextLightboxRequest) -> f64 {
    (r.wall_mm * 0.6).max(1.0)
}

/// The width lettering may take: the faceplate less 3 mm on each side.
pub fn text_room(r: &TextLightboxRequest) -> f64 {
    r.width_mm - 2.0 * (face_inset(r) + 3.0)
}

/// The letter height that fits lettering of the size in `sketch.text`'s reply into `max_width`,
/// down to 0.1 mm, or none when it fits as it is.
pub fn fitting_height(call: &Value, reply: &Value, max_width: f64) -> Option<f64> {
    let width = reply["size"]["width"].as_f64()?;
    let height = call["height"].as_f64()?;
    (width > max_width).then(|| ((height * max_width / width * 10.0).floor() / 10.0).max(0.1))
}

pub fn text_steps(r: &TextLightboxRequest, x0: f64) -> Vec<Step> {
    let mut steps = vec![
        // Sketch 0: outer shell outline
        xy_sketch_step([x0, 0.0, 0.0]),
        Step {
            command: "sketch.rectangle.rounded",
            params: json!({
                "p0": [0.0, 0.0],
                "p1": [round(r.width_mm), round(r.height_mm)],
                "radius": round(r.corner_radius_mm),
            }),
            part: NO_BODY,
            creates: false,
        },
        finish_sketch_step(),
        // Backplate (part 0: Lightbox Shell)
        Step {
            command: "solid.extrude",
            params: json!({
                "sketch": "$sketch:0",
                "distance": round(r.back_mm),
                "operation": "new",
                "body_name": "Lightbox Shell",
            }),
            part: 0,
            creates: true,
        },
        // Perimeter thin wall
        Step {
            command: "solid.extrude",
            params: json!({
                "sketch": "$sketch:0",
                "distance": round(r.depth_mm),
                "thin": true,
                "thickness": round(r.wall_mm),
                "operation": "join",
            }),
            part: 0,
            creates: false,
        },
    ];

    if r.cable_slot_mm > 0.0 {
        let cx = x0 + r.width_mm / 2.0;
        let half = r.cable_slot_mm / 2.0;
        steps.push(block_step(
            0,
            false,
            "",
            [cx - half, -r.wall_mm - OVERRUN, r.back_mm],
            [
                cx + half,
                r.wall_mm + OVERRUN,
                (r.back_mm + r.cable_slot_mm).min(r.depth_mm - 2.0),
            ],
            "cut",
        ));
    }

    // Sketch 1: faceplate at z = depth_mm
    let inset = face_inset(r);
    let face_radius = (r.corner_radius_mm - inset).max(1.0);
    steps.extend([
        xy_sketch_step([x0, 0.0, r.depth_mm]),
        Step {
            command: "sketch.rectangle.rounded",
            params: json!({
                "p0": [round(inset), round(inset)],
                "p1": [round(r.width_mm - inset), round(r.height_mm - inset)],
                "radius": round(face_radius),
            }),
            part: NO_BODY,
            creates: false,
        },
        finish_sketch_step(),
        Step {
            command: "solid.extrude",
            params: json!({
                "sketch": "$sketch:1",
                "distance": round(r.face_mm),
                "operation": "new",
                "body_name": "Lightbox Faceplate",
            }),
            part: 1,
            creates: true,
        },
    ]);

    // Sketch 2: raised lettering on faceplate at z = depth_mm + face_mm
    let mut text_params = json!({
        "text": r.lettering,
        "at": [round(r.width_mm / 2.0), round(r.height_mm / 2.0)],
        "align": "center",
        "vertical_align": "middle",
        "height": round(r.font_size_mm),
    });
    if !r.font.is_empty() {
        text_params["font"] = json!(r.font);
    }
    steps.extend([
        xy_sketch_step([x0, 0.0, r.depth_mm + r.face_mm]),
        Step {
            command: "sketch.text",
            params: text_params,
            part: NO_BODY,
            creates: false,
        },
        finish_sketch_step(),
        Step {
            command: "solid.extrude",
            params: json!({
                "sketch": "$sketch:2",
                "distance": 1.2,
                "operation": "join",
            }),
            part: 1,
            creates: false,
        },
    ]);

    steps
}

pub fn shape_request(params: &Value) -> Result<ShapeLightboxRequest, PlanError> {
    let shape = choice(
        params,
        "shape",
        "hex",
        &["rounded-rect", "hex", "oct", "circle-poly"],
    )?;
    let size_mm = number(params, "size_mm", 120.0, (50.0, 350.0))?;
    let depth_mm = number(params, "depth_mm", 30.0, (15.0, 80.0))?;
    let wall_mm = number(params, "wall_mm", 2.4, (1.6, 6.0))?;
    let back_mm = number(params, "back_mm", 2.0, (1.2, 5.0))?;
    let face_mm = number(params, "face_mm", 1.2, (0.8, 3.5))?;
    let cable_slot_mm = number(params, "cable_slot_mm", 6.0, (0.0, 16.0))?;

    if back_mm >= depth_mm - 5.0 {
        return Err(field(
            "back_mm",
            "backplate must leave at least 5 mm internal cavity depth",
        ));
    }

    Ok(ShapeLightboxRequest {
        shape,
        size_mm,
        depth_mm,
        wall_mm,
        back_mm,
        face_mm,
        cable_slot_mm,
    })
}

pub fn shape_steps(r: &ShapeLightboxRequest, x0: f64) -> Vec<Step> {
    let radius = r.size_mm / 2.0;
    let cx = radius;
    let cy = radius;
    let inset = (r.wall_mm * 0.6).max(1.0);

    let shape_cmd = |rad: f64| -> Step {
        match r.shape.as_str() {
            "rounded-rect" => Step {
                command: "sketch.rectangle.rounded",
                params: json!({
                    "p0": [round(cx - rad), round(cy - rad)],
                    "p1": [round(cx + rad), round(cy + rad)],
                    "radius": round((rad * 0.18).clamp(2.0, 24.0)),
                }),
                part: NO_BODY,
                creates: false,
            },
            "oct" => Step {
                command: "sketch.polygon.inscribed",
                params: json!({
                    "center": [round(cx), round(cy)],
                    "radius": round(rad),
                    "sides": 8,
                    "angle": 22.5,
                }),
                part: NO_BODY,
                creates: false,
            },
            "circle-poly" => Step {
                command: "sketch.polygon.inscribed",
                params: json!({
                    "center": [round(cx), round(cy)],
                    "radius": round(rad),
                    "sides": 32,
                    "angle": 0.0,
                }),
                part: NO_BODY,
                creates: false,
            },
            _ => Step {
                command: "sketch.polygon.inscribed",
                params: json!({
                    "center": [round(cx), round(cy)],
                    "radius": round(rad),
                    "sides": 6,
                    "angle": 0.0,
                }),
                part: NO_BODY,
                creates: false,
            },
        }
    };

    let mut steps = vec![
        xy_sketch_step([x0, 0.0, 0.0]),
        shape_cmd(radius),
        finish_sketch_step(),
        Step {
            command: "solid.extrude",
            params: json!({
                "sketch": "$sketch:0",
                "distance": round(r.back_mm),
                "operation": "new",
                "body_name": "Lightbox Shell",
            }),
            part: 0,
            creates: true,
        },
        Step {
            command: "solid.extrude",
            params: json!({
                "sketch": "$sketch:0",
                "distance": round(r.depth_mm),
                "thin": true,
                "thickness": round(r.wall_mm),
                "operation": "join",
            }),
            part: 0,
            creates: false,
        },
    ];

    if r.cable_slot_mm > 0.0 {
        let half = r.cable_slot_mm / 2.0;
        let wall_y = match r.shape.as_str() {
            "hex" => cy - radius * 0.8660254,
            "oct" => cy - radius * 0.9238795,
            _ => 0.0,
        };
        steps.push(block_step(
            0,
            false,
            "",
            [x0 + cx - half, wall_y - r.wall_mm - OVERRUN, r.back_mm],
            [
                x0 + cx + half,
                wall_y + r.wall_mm + OVERRUN,
                (r.back_mm + r.cable_slot_mm).min(r.depth_mm - 2.0),
            ],
            "cut",
        ));
    }

    steps.extend([
        xy_sketch_step([x0, 0.0, r.depth_mm]),
        shape_cmd((radius - inset).max(10.0)),
        finish_sketch_step(),
        Step {
            command: "solid.extrude",
            params: json!({
                "sketch": "$sketch:1",
                "distance": round(r.face_mm),
                "operation": "new",
                "body_name": "Lightbox Faceplate",
            }),
            part: 1,
            creates: true,
        },
    ]);

    steps
}

pub fn sketch_request(params: &Value) -> Result<SketchLightboxRequest, PlanError> {
    let (sketch, profiles) = selection_sketch(params, "profiles")?;
    let depth_mm = number(params, "depth_mm", 30.0, (15.0, 80.0))?;
    let wall_mm = number(params, "wall_mm", 2.4, (1.6, 6.0))?;
    let back_mm = number(params, "back_mm", 2.0, (1.2, 5.0))?;
    let face_mm = number(params, "face_mm", 1.2, (0.8, 3.5))?;

    if back_mm >= depth_mm - 5.0 {
        return Err(field(
            "back_mm",
            "backplate must leave at least 5 mm internal cavity depth",
        ));
    }

    Ok(SketchLightboxRequest {
        sketch,
        profiles,
        depth_mm,
        wall_mm,
        back_mm,
        face_mm,
    })
}

pub fn sketch_steps(r: &SketchLightboxRequest) -> Vec<Step> {
    let mut steps = vec![
        Step {
            command: "solid.extrude",
            params: json!({
                "sketch": r.sketch,
                "distance": round(r.back_mm),
                "operation": "new",
                "body_name": "Sketch Lightbox Shell",
            }),
            part: 0,
            creates: true,
        },
        Step {
            command: "solid.extrude",
            params: json!({
                "sketch": r.sketch,
                "distance": round(r.depth_mm),
                "thin": true,
                "thickness": round(r.wall_mm),
                "operation": "join",
            }),
            part: 0,
            creates: false,
        },
        Step {
            command: "solid.extrude",
            params: json!({
                "sketch": r.sketch,
                "start_offset": round(r.depth_mm),
                "distance": round(r.face_mm),
                "operation": "new",
                "body_name": "Sketch Lightbox Faceplate",
            }),
            part: 1,
            creates: true,
        },
    ];
    if !r.profiles.is_empty() {
        for step in &mut steps {
            step.params["profiles"] = json!(r.profiles);
        }
    }
    steps
}

/// The look of a faceplate lit from behind, or none while the preview is off.
pub fn glow(params: &Value, faceplate: &str) -> Result<Option<Value>, PlanError> {
    let lights = ["off", "warm-white", "neutral-white", "cool-white", "red", "amber", "green", "blue"];
    let color = match choice(params, "light_preview", "off", &lights)?.as_str() {
        "warm-white" => "#ffd6a1",
        "neutral-white" => "#fff3e0",
        "cool-white" => "#dfeaff",
        "red" => "#ff3b30",
        "amber" => "#ffa21a",
        "green" => "#3ddc5a",
        "blue" => "#3a7bff",
        _ => return Ok(None),
    };
    Ok(Some(json!({
        "bodies": [faceplate],
        "color": color,
        "emissive": {"color": color, "strength": 1.0},
    })))
}

pub fn text_reply(r: &TextLightboxRequest, names: &[String], letter_height_mm: f64) -> Value {
    json!({
        "bodies": names,
        "letter_height_mm": round(letter_height_mm),
        "lettering": r.lettering,
        "width_mm": round(r.width_mm),
        "height_mm": round(r.height_mm),
        "depth_mm": round(r.depth_mm),
    })
}

pub fn shape_reply(r: &ShapeLightboxRequest, names: &[String]) -> Value {
    json!({
        "bodies": names,
        "shape": r.shape,
        "size_mm": round(r.size_mm),
        "depth_mm": round(r.depth_mm),
    })
}

pub fn sketch_reply(r: &SketchLightboxRequest, names: &[String]) -> Value {
    json!({
        "bodies": names,
        "sketch": r.sketch,
        "depth_mm": round(r.depth_mm),
    })
}

pub fn dialog_patches(entry: &str, values: &Value, saved_wall: Option<f64>) -> Value {
    let mut patched = values.clone();
    if patched.get("wall_mm").is_none()
        && let Some(w) = saved_wall
        && let Some(obj) = patched.as_object_mut()
    {
        obj.insert("wall_mm".into(), json!(w));
    }

    let mut out = match entry {
        "text-lightbox" => {
            let Ok(r) = text_request(&patched) else {
                return json!({});
            };
            let perim = 2.0 * (r.width_mm + r.height_mm - 2.0 * r.wall_mm).max(20.0);
            let leds = ((perim / 1000.0) * 60.0).ceil() as usize;
            let watts = (leds as f64) * 0.24;
            json!({
                "depth_mm": {
                    "hint": format!(
                        "LED perimeter: {:.0} mm (~{} LEDs @ 60/m) | Est. {:.1} W ({:.2} A @ 5V)",
                        perim, leds, watts, watts / 5.0
                    )
                }
            })
        }
        "shape-lightbox" => {
            let Ok(r) = shape_request(&patched) else {
                return json!({});
            };
            let perim = std::f64::consts::PI * (r.size_mm - 2.0 * r.wall_mm).max(20.0);
            let leds = ((perim / 1000.0) * 60.0).ceil() as usize;
            let watts = (leds as f64) * 0.24;
            json!({
                "depth_mm": {
                    "hint": format!(
                        "LED perimeter: {:.0} mm (~{} LEDs @ 60/m) | Est. {:.1} W ({:.2} A @ 5V)",
                        perim, leds, watts, watts / 5.0
                    )
                }
            })
        }
        _ => json!({}),
    };

    if let Some(w) = saved_wall
        && (1.2..=6.0).contains(&w)
        && let Some(obj) = out.as_object_mut()
    {
        obj.insert("wall_mm".into(), json!({ "default": w }));
    }
    out
}
