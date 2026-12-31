//! The joints of a glTF file become rows and sheets of cloth whatever order they have, and what is no cloth is refused with the
//! name of a node (cloth contract, CLO-2 to CLO-4, CLO-29 and CLO-30).

use assets3d::{Asset3dError, ClothRules3d};
use serde_json::{Value, json};

fn glb(root: &Value) -> Vec<u8> {
    let mut text = root.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    for word in [2, 20 + text.len() as u32, text.len() as u32, 0x4E4F_534A] {
        out.extend(word.to_le_bytes());
    }
    out.extend(text);
    out
}

/// A skeleton whose joints say by name what they hang on. The first hangs on nothing.
#[derive(Clone)]
struct Model(Vec<(String, String, Value)>);

impl Model {
    fn new() -> Self {
        Self(vec![("hip".into(), String::new(), json!({}))])
    }

    fn joint(&mut self, name: &str, over: &str, linterna: Value) {
        self.0.push((name.into(), over.into(), linterna));
    }

    /// Joints `name0`, `name1` and so on that hang on `over` and are a row.
    fn row(&mut self, name: &str, over: &str, sheet: &str, row: u32, links: usize) {
        for k in 0..links {
            let mut cloth = json!({"sheet": sheet, "row": row});
            if k == 0 {
                cloth["out"] = json!([0, 0, 1]);
                if row == 0 {
                    cloth["settings"] = json!({"radius": 0.02, "back": [0, 0]});
                }
            }
            let over = match k {
                0 => over.to_owned(),
                _ => format!("{name}{}", k - 1),
            };
            self.joint(&format!("{name}{k}"), &over, json!({ "cloth": cloth }));
        }
    }

    fn change(&mut self, name: &str, change: impl Fn(&mut Value)) {
        let joint = self.0.iter_mut().find(|j| j.0 == name).unwrap();
        change(&mut joint.2);
    }

    /// The file, with its nodes and the joints of its skin in this order.
    fn file(&self, order: &[usize]) -> Vec<u8> {
        let place = |name: &str| order.iter().position(|&i| self.0[i].0 == name);
        let node = |&i: &usize| {
            let (name, _, linterna) = &self.0[i];
            let below = self.0.iter().filter(|j| j.1 == *name);
            let below: Vec<_> = below.map(|j| place(&j.0).unwrap()).collect();
            json!({"name": name, "children": below, "translation": [0, -1, 0], "extras": {"linterna": linterna}})
        };
        let joints: Vec<usize> = (0..order.len()).collect();
        glb(&json!({
            "asset": {"version": "2.0", "extras": {"renderForward": "-Z"}},
            "scenes": [{"nodes": [place("hip")]}],
            "nodes": order.iter().map(node).collect::<Vec<_>>(),
            "skins": [{"joints": joints}],
        }))
    }

    fn read(&self) -> Result<ClothRules3d, Asset3dError> {
        let order: Vec<usize> = (0..self.0.len()).collect();
        ClothRules3d::from_glb(&self.file(&order))
    }

    /// The node that the error names, and what it says.
    fn refused(&self) -> (String, String) {
        match self.read() {
            Err(Asset3dError::BadJointRule { joint, problem }) => (joint, problem),
            other => panic!("{other:?}"),
        }
    }

    fn is_refused(&self, joint: &str, problem: &str) {
        let (named, said) = self.refused();
        assert_eq!(named, joint, "{said}");
        assert!(
            said.starts_with("cloth: ") && said.contains(problem),
            "{said}"
        );
    }
}

/// A closed coat of four rows, a strip on its hem, and a plait.
fn coat() -> Model {
    let mut model = Model::new();
    for row in 0..4 {
        model.row(&format!("coat_{row}_"), "hip", "coat", row, 3);
    }
    model.change("coat_0_0", |j| {
        j["cloth"]["settings"]["closed"] = json!(true)
    });
    model.row("strip_", "coat_2_2", "a strip", 0, 2);
    model.row("plait_", "hip", "plait", 0, 4);
    model
}

/// The names of the first and last joints, by sheets and rows, for joints in this order.
fn ends(model: &Model, order: &[usize]) -> Vec<Vec<[String; 2]>> {
    let rules = ClothRules3d::from_glb(&model.file(order)).unwrap();
    assert_eq!(rules.joints as usize, order.len());
    let name = |joint: u16| model.0[order[usize::from(joint)]].0.clone();
    let rows = |sheet: &assets3d::ClothSheetRule3d| {
        let ends = sheet.rows.iter().map(|r| [name(r.first), name(r.last)]);
        ends.collect()
    };
    rules.sheets.iter().map(rows).collect()
}

#[test]
fn rows_and_sheets_come_out_the_same_for_any_order_of_nodes() {
    let model = coat();
    let mut order: Vec<usize> = (0..model.0.len()).collect();
    let expected = ends(&model, &order);
    let first: Vec<_> = expected.iter().map(|s| s[0][0].as_str()).collect();
    assert_eq!(first, ["strip_0", "coat_0_0", "plait_0"]);
    let coat = |row: usize| [format!("coat_{row}_0"), format!("coat_{row}_2")];
    assert_eq!(expected[1], [0, 1, 2, 3].map(coat));
    let mut seed = 7usize;
    for _ in 0..40 {
        for i in (1..order.len()).rev() {
            seed = (seed * 1_103 + 12_345) % 65_521;
            order.swap(i, seed % (i + 1));
        }
        assert_eq!(ends(&model, &order), expected, "{order:?}");
    }
}

#[test]
fn sheets_go_by_the_bytes_of_their_names() {
    // In no language's order: capitals first, 10 before 9, and letters with accents after z.
    let names = [
        "\u{e9}",
        "z",
        "a",
        "Z",
        "9",
        "10",
        "",
        "\u{1F9E5}",
        "\u{FF41}",
    ];
    let mut model = Model::new();
    for (i, name) in names.iter().enumerate() {
        model.row(&format!("n{i}_"), "hip", name, 0, 1);
    }
    let rules = model.read().unwrap();
    let joints = rules
        .sheets
        .iter()
        .map(|s| usize::from(s.rows[0].first) - 1);
    let sorted: Vec<&str> = joints.map(|i| names[i]).collect();
    let expected = [
        "",
        "10",
        "9",
        "Z",
        "a",
        "z",
        "\u{e9}",
        "\u{FF41}",
        "\u{1F9E5}",
    ];
    assert_eq!(sorted, expected);
}

#[test]
fn rows_are_numbered_from_0_without_a_gap() {
    let mut model = coat();
    model.row("far_", "hip", "coat", 5, 2);
    model.is_refused("far_0", "sheet \"coat\" has a row 5 and no row 4");
    let mut model = Model::new();
    model.row("one_", "hip", "s", 1, 2);
    model.is_refused("one_0", "sheet \"s\" has a row 1 and no row 0");
}

#[test]
fn the_joints_of_a_row_are_one_chain() {
    // A second joint on the first, one that hangs elsewhere, and one with another joint between.
    for over in ["coat_1_0", "hip", "plait_3"] {
        let mut model = coat();
        model.joint("odd", over, json!({"cloth": {"sheet": "coat", "row": 1}}));
        let (_, said) = model.refused();
        let problem = "the joints of row 1 of sheet \"coat\" are not one chain";
        assert!(said.contains(problem), "{over}: {said}");
    }
    let mut model = coat();
    model.change("coat_1_1", |j| *j = json!({}));
    model.is_refused("coat_1_2", "are not one chain");
    // A number that is given twice.
    let mut model = coat();
    model.row("twin_", "hip", "coat", 1, 3);
    model.is_refused("twin_0", "are not one chain");
    let mut model = Model::new();
    model.row("deep_", "hip", "s", 0, 16);
    assert!(model.read().is_ok());
    model.joint(
        "more",
        "deep_15",
        json!({"cloth": {"sheet": "s", "row": 0}}),
    );
    model.is_refused("more", "a row has more than 16 joints");
}

#[test]
fn a_ring_has_three_rows() {
    let ring = |rows: u32| {
        let mut model = Model::new();
        for row in 0..rows {
            model.row(&format!("r{row}_"), "hip", "ring", row, 2);
        }
        let close = |j: &mut Value| j["cloth"]["settings"]["closed"] = json!(true);
        model.change("r0_0", close);
        model
    };
    assert!(ring(3).read().unwrap().sheets[0].closed);
    ring(2).is_refused("r0_0", "a closed sheet has three rows or more");
}

#[test]
fn nothing_hangs_on_itself() {
    let mut model = coat();
    model.row("own_", "coat_1_1", "coat", 4, 1);
    model.is_refused("own_0", "a row hangs on its own sheet");
    // Three sheets, each with a row that hangs on the one before, and the first on the last.
    let mut model = Model::new();
    model.row("x", "hip", "a", 0, 1);
    model.row("y", "x0", "b", 0, 1);
    model.row("z", "y0", "c", 0, 1);
    assert_eq!(model.read().unwrap().sheets.len(), 3);
    model.row("u", "hip", "c", 1, 1);
    model.row("v", "u0", "a", 1, 1);
    model.is_refused("x0", "the sheet hangs on itself by way of others");
}

#[test]
fn a_joint_of_a_cloth_has_no_spring_and_no_collider() {
    let mut model = coat();
    model.change("coat_1_1", |j| j["spring"] = json!({}));
    model.is_refused("coat_1_1", "cloth and spring do not go together");
    for collider in [json!({"radius": 1}), json!([{"radius": 1}])] {
        let mut model = coat();
        model.change("strip_1", |j| j["collider"] = collider.clone());
        model.is_refused("strip_1", "cloth and collider do not go together");
    }
    // A limit is no matter, and a word is what physics makes of a mesh.
    let mut model = coat();
    model.change("coat_1_1", |j| {
        j["limit"] = json!({"kind": "hinge", "axis": [1, 0, 0], "min": 0, "max": 9});
        j["collider"] = json!("trimesh");
    });
    assert!(model.read().is_ok());
}

#[test]
fn a_model_has_128_sheets_and_1024_points_at_most() {
    let sheets = |count: usize, links: usize| {
        let mut model = Model::new();
        for i in 0..count {
            model.row(&format!("s{i:03}_"), "hip", &format!("{i:03}"), 0, links);
        }
        model
    };
    // 128 rows of 7 joints have 8 points each.
    let full = sheets(128, 7);
    assert_eq!(full.read().unwrap().sheets.len(), 128);
    sheets(129, 1).is_refused("s128_0", "at most 128 sheets");
    let mut over = full;
    over.row("last_", "hip", "127", 1, 1);
    over.is_refused("last_0", "at most 1024 points");
}

#[test]
fn a_joint_without_a_name_is_named_by_its_node() {
    let settings = json!({"radius": 0, "back": [0, 0], "closed": true});
    let cloth = json!({"sheet": "s", "row": 0, "out": [0, 0, 1], "settings": settings});
    let file = glb(&json!({
        "asset": {"version": "2.0"}, "scenes": [{"nodes": [1]}],
        "nodes": [{"extras": {"linterna": {"cloth": cloth}}}, {"children": [0]}],
        "skins": [{"joints": [1, 0]}],
    }));
    match ClothRules3d::from_glb(&file) {
        Err(Asset3dError::BadJointRule { joint, .. }) => assert_eq!(joint, "node 0"),
        other => panic!("{other:?}"),
    }
}
