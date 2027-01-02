use super::*;

fn rules(source: &str) -> Vec<&'static str> {
    scan("crates/render/src/d3/example.rs", source)
        .unwrap()
        .into_iter()
        .map(|f| f.rule)
        .collect()
}

#[test]
fn detects_scans_in_loop_and_callback_but_not_loop_input() {
    let src = r#"fn draw() {
        for id in ids.iter().find(|x| x.ok()) {
            objects.iter().find(|o| o.id==id);
        }
        ids.par_iter().for_each(|i| { names.iter().position(|n| n==i); });
    }"#;
    assert_eq!(rules(src), ["rescan", "rescan"]);
}

#[test]
fn classifies_gpu_and_animation() {
    let src = r#"fn draw() {
        for actor in crowd {
            device.create_buffer(&desc);
            queue.write_buffer(buf,0,data);
            actor.skin_matrices(rig);
            pass.draw_indexed(r,0,0..1);
        }
    }"#;
    assert_eq!(rules(src), ["gpu-resource", "gpu-transfer", "pose", "draw"]);
}

#[test]
fn tracks_real_locations_and_suppresses_strings_comments_and_cold_code() {
    let src = r#"fn setup(){ let _ = vec![0;32]; }
        fn tick(){ let x="buf.lock()"; // a.to_vec();
            for x in 0..10 {
                let s = format!("{}", x);
            }
        }"#;
    let found = scan("src/game.rs", src).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].line, found[0].outer), (4, Some(3)));
}

#[test]
fn tracks_helper_under_loop() {
    assert_eq!(
        rules("fn lookup(){ pool.iter().find(check); } fn step(){for e in actors {lookup();}}"),
        ["rescan"]
    );
}

#[test]
fn rejects_invalid_input() {
    assert!(scan("file.rs", "fn test(").is_err());
}

#[test]
fn skips_cheap_ranges_joins_and_free_functions() {
    assert!(rules("fn tick(){ for a in x {p.join(a);(0..3).any(f); (0..s.len()).contains(&i); position(a);}}").is_empty());
}

#[test]
fn handles_while_conditions_and_qualified_factory_calls() {
    assert_eq!(
        rules("fn tick(){while work.iter().any(ready){let a=std::vec::Vec::with_capacity(32);}}"),
        ["rescan", "allocate"]
    );
}

#[test]
fn distinguishes_queue_and_skin_submit() {
    let source = "fn render(){bones.submit(&mut skins); gpu.queue.submit(commands); queue.submit(commands);}";
    assert_eq!(rules(source), ["gpu-sync", "gpu-sync"]);
}

#[test]
fn inventory_keeps_private_and_required_methods() {
    let ast = syn::parse_file(
        "mod inner { trait Api { fn required(&self); } pub struct T; impl T { fn local() {} } }",
    )
    .unwrap();
    let rows = crate::inventory::items(&ast);
    assert!(
        rows.iter()
            .any(|r| r["name"] == "required" && r["kind"] == "trait method" && r["body"] == false)
    );
    assert!(
        rows.iter()
            .any(|r| r["name"] == "local" && r["body"] == true)
    );
    assert!(rows.iter().any(|r| r["name"] == "inner"));
}
