use super::*;

fn json() -> serde_json::Value {
    serde_json::from_str(include_str!("../../data/stages.json")).unwrap()
}
#[test]
fn custom_stage_and_animation_layers_do_not_require_a_new_enum_variant() {
    let mut source = json();
    let count = source["stages"].as_array().unwrap().len();
    let mut custom = source["stages"][0].clone();
    custom["id"] = "custom-stadium".into();
    custom["layers"][2]["frames"] = 4.into();
    custom["layers"][2]["frame_ticks"] = 6.into();
    source["stages"].as_array_mut().unwrap().push(custom);
    let parsed = StageCatalog::from_json(&source.to_string()).unwrap();
    assert_eq!(parsed.stages.len(), count + 1);
    assert_eq!(parsed.stages[count].id, "custom-stadium");
    assert_eq!(parsed.stages[count].layers[2].frames, 4);
}
#[test]
fn unknown_targets_and_duplicate_stage_ids_are_rejected() {
    let mut source = json();
    source["stages"][0]["controllers"][0]["targets"][0] = "missing".into();
    assert!(StageCatalog::from_json(&source.to_string()).is_err());
    let mut source = json();
    source["stages"][1]["id"] = "arena-one".into();
    assert!(StageCatalog::from_json(&source.to_string()).is_err());
}
#[test]
fn asset_paths_and_ground_geometry_stay_within_the_pack() {
    for path in [
        "../private.png",
        "https://example.test/file.png",
        "C:\\file.png",
        "/root.png",
    ] {
        assert!(!safe_asset(path));
    }
    assert!(safe_asset("arenas/custom/animated-crowd.png"));
    let mut source = json();
    source["stages"][0]["ground_y"] = 250.into();
    assert!(StageCatalog::from_json(&source.to_string()).is_err());
}
#[test]
fn parallax_and_controller_timelines_keep_depth_and_loop_boundaries() {
    let catalog = StageCatalog::default();
    let layers = &catalog.stages[0].layers;
    let sky = layers.iter().find(|l| l.kind == "sky").unwrap();
    let near = layers.iter().find(|l| l.id == "pitch").unwrap();
    assert!(near.offset(60.0).abs() > sky.offset(60.0).abs());
    let mut controller = catalog.stages[0].controllers[0].clone();
    controller.start_tick = 10.0;
    controller.duration = 20.0;
    controller.loop_ticks = 40.0;
    assert_eq!(controller.timeline(9.0), None);
    assert_eq!(controller.timeline(10.0), Some(0.0));
    assert_eq!(controller.timeline(30.0), None);
    assert_eq!(controller.timeline(50.0), Some(0.0));
}
