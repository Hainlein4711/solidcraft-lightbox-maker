#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

#[allow(dead_code)]
mod common;
mod led_rail;
mod lightbox;

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ path: "wit", world: "command-dialog-plugin" });

    use craft::plugin::types::{FieldFailure, PluginError};
    use craft::plugin::{commands, forms, storage, user_storage};
    use exports::craft::plugin::dialog_provider;
    use exports::craft::plugin::entry::Guest;
    use serde_json::{Value, json};

    use crate::common::{self, PlanError, Step};
    use crate::{led_rail, lightbox};

    struct Plugin;

    impl Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            let params: Value =
                serde_json::from_str(&params).map_err(|e| invalid("params", e.to_string()))?;
            common::object(&params).map_err(from_plan)?;
            let result = match entry.as_str() {
                "text-lightbox" => run_text_lightbox(&params),
                "shape-lightbox" => run_shape_lightbox(&params),
                "sketch-lightbox" => run_sketch_lightbox(&params),
                "led-clip-rail" => run_led_clip_rail(&params),
                "edit-last" => run_edit_last(false),
                "replace-last" => run_edit_last(true),
                other => Err(invalid("entry", format!("unknown entry: {other}"))),
            };
            if result.is_ok() && !matches!(entry.as_str(), "edit-last" | "replace-last") {
                let _ = commands::run("view.fit", "{}");
                if !is_preview() {
                    let saved = json!({ "entry": entry, "params": params });
                    let _ = storage::put_blob(
                        "last_run.json",
                        saved.to_string().as_bytes(),
                        false,
                        false,
                    );
                    if let Some(w) = params.get("wall_mm").and_then(Value::as_f64) {
                        let _ = user_storage::set("wall_mm", &json!(w).to_string());
                    }
                }
            }
            result
        }
    }

    impl dialog_provider::Guest for Plugin {
        fn update_fields(entry: String, values: String) -> Result<String, PluginError> {
            let parsed: Value =
                serde_json::from_str(&values).map_err(|e| invalid("values", e.to_string()))?;
            let saved_wall = user_storage::get("wall_mm")
                .ok()
                .flatten()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|v| v.as_f64());
            Ok(lightbox::dialog_patches(&entry, &parsed, saved_wall).to_string())
        }
    }

    fn is_preview() -> bool {
        commands::run("plugin.preview", "{}")
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.get("preview")?.as_bool())
            .unwrap_or(false)
    }

    /// Reopens the last dialog. With `replace` SolidCraft also takes back the step that made the
    /// part. It does so only while that step is the newest one, so later work is never lost.
    fn run_edit_last(replace: bool) -> Result<String, PluginError> {
        let Ok(bytes) = storage::get_blob(None, "last_run.json", 0, 1_048_576) else {
            return Err(invalid(
                "edit-last",
                "no previous lightbox found in this design yet: create a lightbox first",
            ));
        };
        if bytes.is_empty() {
            return Err(invalid(
                "edit-last",
                "no previous lightbox found in this design yet: create a lightbox first",
            ));
        }
        let text = String::from_utf8(bytes)
            .map_err(|e| invalid("edit-last", format!("invalid stored UTF-8: {e}")))?;
        let saved: Value = serde_json::from_str(&text)
            .map_err(|e| invalid("edit-last", format!("invalid stored JSON: {e}")))?;
        let entry = saved
            .get("entry")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| invalid("edit-last", "stored run has no entry name"))?;
        let params = saved.get("params").cloned().unwrap_or_else(|| json!({}));
        if replace && is_preview() {
            return Ok(json!({"opened": false, "entry": entry}).to_string());
        }
        match forms::open(entry, &params.to_string()) {
            Ok(()) if replace => {
                commands::run("plugin.undo_own", "{}")?;
                Ok(json!({"opened": true, "replaces": true, "entry": entry, "params": params}).to_string())
            }
            Ok(()) => Ok(json!({"opened": true, "entry": entry, "params": params}).to_string()),
            Err(_) => Ok(json!({
                "opened": false,
                "entry": entry,
                "params": params,
                "note": "Run Edit Last Lightbox interactively in SolidCraft to reopen the pre-filled dialog."
            })
            .to_string()),
        }
    }

    fn run_steps(steps: &[Step], names: Vec<String>) -> Result<Vec<String>, PluginError> {
        Ok(run_steps_fitting(steps, names, f64::INFINITY)?.0)
    }

    /// Runs the steps with lettering wider than `max_width` made smaller. Also gives the letter
    /// height used, when that is not the one asked for.
    fn run_steps_fitting(
        steps: &[Step],
        mut names: Vec<String>,
        max_width: f64,
    ) -> Result<(Vec<String>, Option<f64>), PluginError> {
        let mut fitted = None;
        let mut sketches: Vec<Value> = Vec::new();
        for step in steps {
            let mut call = step.params.clone();
            common::resolve_sketch_refs(&mut call, &sketches).map_err(from_plan)?;
            if !step.creates
                && let Some(target) = names.get(step.part)
            {
                call["targets"] = json!([target]);
            }
            let reply = commands::run(step.command, &call.to_string())?;
            if step.command == "sketch.text" {
                let text = parse(&reply)?;
                if let Some(height) = lightbox::fitting_height(&call, &text, max_width) {
                    let edit = json!({"link": text["link"], "height": height});
                    commands::run("sketch.edit_text", &edit.to_string())?;
                    fitted = Some(height);
                }
            }
            if step.command == common::SKETCH_CREATE {
                let id = common::sketch_id(&parse(&reply)?)
                    .ok_or_else(|| invalid("reply", "sketch.create gave no sketch id"))?;
                sketches.push(id);
            }
            if step.creates
                && let Some(slot) = names.get_mut(step.part)
            {
                *slot = created(&reply, slot);
            }
        }
        Ok((names, fitted))
    }

    fn origin() -> Result<f64, PluginError> {
        let measure = parse(&commands::run("inspect.measure", "{}")?)?;
        Ok(common::origin_x(&measure))
    }

    fn run_text_lightbox(params: &Value) -> Result<String, PluginError> {
        let r = lightbox::text_request(params).map_err(from_plan)?;
        let x = origin()?;
        let (names, fitted) = run_steps_fitting(
            &lightbox::text_steps(&r, x),
            vec!["Lightbox Shell".into(), "Lightbox Faceplate".into()],
            lightbox::text_room(&r),
        )?;
        light(params, &names)?;
        Ok(lightbox::text_reply(&r, &names, fitted.unwrap_or(r.font_size_mm)).to_string())
    }

    fn run_shape_lightbox(params: &Value) -> Result<String, PluginError> {
        let r = lightbox::shape_request(params).map_err(from_plan)?;
        let x = origin()?;
        let names = run_steps(
            &lightbox::shape_steps(&r, x),
            vec!["Lightbox Shell".into(), "Lightbox Faceplate".into()],
        )?;
        light(params, &names)?;
        Ok(lightbox::shape_reply(&r, &names).to_string())
    }

    fn run_sketch_lightbox(params: &Value) -> Result<String, PluginError> {
        let r = lightbox::sketch_request(params).map_err(from_plan)?;
        let names = run_steps(
            &lightbox::sketch_steps(&r),
            vec![
                "Sketch Lightbox Shell".into(),
                "Sketch Lightbox Faceplate".into(),
            ],
        )?;
        light(params, &names)?;
        Ok(lightbox::sketch_reply(&r, &names).to_string())
    }

    /// Lights the faceplate, the second body, when the preview is on.
    fn light(params: &Value, names: &[String]) -> Result<(), PluginError> {
        let faceplate = names.get(1).map(String::as_str).unwrap_or_default();
        if let Some(look) = lightbox::glow(params, faceplate).map_err(from_plan)? {
            commands::run("appearance.assign", &look.to_string())?;
        }
        Ok(())
    }

    fn run_led_clip_rail(params: &Value) -> Result<String, PluginError> {
        let r = led_rail::request(params).map_err(from_plan)?;
        let x = origin()?;
        let names = run_steps(&led_rail::steps(&r, x), vec!["LED Clip Rail".into()])?;
        Ok(led_rail::reply(&r, names.first().map(String::as_str).unwrap_or("")).to_string())
    }

    fn parse(reply: &str) -> Result<Value, PluginError> {
        serde_json::from_str(reply).map_err(|e| invalid("reply", e.to_string()))
    }

    fn created(reply: &str, default: &str) -> String {
        parse(reply)
            .ok()
            .and_then(|v| {
                v.get("created_bodies")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(Value::as_str)
                    .map(String::from)
            })
            .unwrap_or_else(|| default.to_string())
    }

    fn invalid(field: &str, reason: impl Into<String>) -> PluginError {
        PluginError::InvalidInput(FieldFailure {
            field: field.into(),
            reason: reason.into(),
        })
    }

    fn from_plan(err: PlanError) -> PluginError {
        match err {
            PlanError::Field { field, reason } => invalid(field, reason),
        }
    }

    export!(Plugin);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::{led_rail, lightbox};

    #[test]
    fn text_lightbox_rejects_oversized_corner_radius() {
        let err = lightbox::text_request(&json!({"height_mm": 60, "corner_radius_mm": 30})).unwrap_err();
        assert!(format!("{err:?}").contains("corner_radius_mm"));
    }

    #[test]
    fn text_lightbox_rejects_empty_lettering() {
        let err = lightbox::text_request(&json!({"lettering": "   "})).unwrap_err();
        assert!(format!("{err:?}").contains("lettering"));
    }

    #[test]
    fn text_lightbox_generates_shell_faceplate_and_lettering() {
        let req = lightbox::text_request(&json!({})).unwrap();
        let steps = lightbox::text_steps(&req, 0.0);
        assert_eq!(steps.len(), 14);
    }

    #[test]
    fn lettering_wider_than_the_faceplate_gets_smaller() {
        let call = json!({"height": 44.0});
        let wide = json!({"size": {"width": 192.0, "height": 45.0}});
        // 44 * 171.12 / 192 = 39.215
        let req = lightbox::text_request(&json!({})).unwrap();
        let room = lightbox::text_room(&req);
        assert!((room - 171.12).abs() < 1e-9);
        assert_eq!(lightbox::fitting_height(&call, &wide, room), Some(39.2));
        assert_eq!(lightbox::fitting_height(&call, &wide, 192.0), None);
        assert_eq!(lightbox::fitting_height(&call, &json!({}), room), None);
    }

    #[test]
    fn shape_lightbox_hex_generates_shell_and_faceplate() {
        let req = lightbox::shape_request(&json!({"shape": "hex"})).unwrap();
        let steps = lightbox::shape_steps(&req, 0.0);
        assert_eq!(steps.len(), 10);
    }

    #[test]
    fn sketch_lightbox_builds_three_extrudes() {
        let req = lightbox::sketch_request(&json!({"profiles": [{"sketch": "Sketch1"}]})).unwrap();
        let steps = lightbox::sketch_steps(&req);
        assert_eq!(steps.len(), 3);
    }

    #[test]
    fn sketch_lightbox_takes_the_picks_the_app_sends() {
        let picks = json!({"profiles": [
            {"type": "profile", "sketch": 2, "index": 1},
            {"type": "profile", "sketch": 2, "index": 3}
        ]});
        let steps = lightbox::sketch_steps(&lightbox::sketch_request(&picks).unwrap());
        for step in &steps {
            assert_eq!(step.params["sketch"], 2);
            assert_eq!(step.params["profiles"], json!([1, 3]));
        }
        // a sketch named without an index is used whole
        let whole = lightbox::sketch_request(&json!({"profiles": ["Sketch1"]})).unwrap();
        assert!(lightbox::sketch_steps(&whole)[0].params.get("profiles").is_none());
        let two = json!({"profiles": [{"sketch": 1, "index": 0}, {"sketch": 2, "index": 0}]});
        assert!(lightbox::sketch_request(&two).is_err());
    }

    #[test]
    fn light_preview_is_off_by_default_and_glows_in_the_picked_colour() {
        assert!(lightbox::glow(&json!({}), "Faceplate").unwrap().is_none());
        assert!(lightbox::glow(&json!({"light_preview": "off"}), "Faceplate").unwrap().is_none());
        assert!(lightbox::glow(&json!({"light_preview": "plaid"}), "Faceplate").is_err());
        let warm = lightbox::glow(&json!({"light_preview": "warm-white"}), "Faceplate").unwrap().unwrap();
        assert_eq!(warm["bodies"], json!(["Faceplate"]));
        assert_eq!(warm["emissive"]["color"], warm["color"]);
        assert!(warm["emissive"]["strength"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn led_clip_rail_adds_clips_and_mounting_holes() {
        let req = led_rail::request(&json!({"clip_count": 3})).unwrap();
        let steps = led_rail::steps(&req, 0.0);
        // 1 base + 2 walls + 3*2 lips + 2 holes = 11
        assert_eq!(steps.len(), 11);
    }

    #[test]
    fn dialog_hook_estimates_led_count_and_power() {
        let patch = lightbox::dialog_patches("text-lightbox", &json!({}), Some(2.8));
        let hint = patch["depth_mm"]["hint"].as_str().unwrap();
        assert!(hint.contains("LEDs"));
        assert!(hint.contains("5V"));
        assert_eq!(patch["wall_mm"]["default"], 2.8);
    }
}
