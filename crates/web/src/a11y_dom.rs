//! Thin `wasm32` DOM applier for [`crate::a11y::AriaMirror`]. Overlays the canvas with
//! `position: fixed; pointer-events: none; opacity: 0.001;` so VoiceOver/TalkBack hit rects stay
//! intact while visuals remain imperceptible. Any DOM failure logs once and disables the mirror.

use crate::a11y::{AriaMirror, AriaOp, DomEvent, MirrorSpec, MirrorTag};
use game::a11y::Politeness;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use ui::a11y::{A11yId, A11yTree};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{
    Document, Element, Event, FocusEvent, HtmlCanvasElement, HtmlElement, HtmlInputElement,
    InputEvent, KeyboardEvent, Node,
};

type EventQueue = Rc<RefCell<Vec<(A11yId, DomEvent)>>>;

/// Manages the hidden DOM/ARIA mirror tree and delegated event listeners on `wasm32`.
#[derive(Default)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) struct DomMirror {
    mirror: AriaMirror,
    root: Option<HtmlElement>,
    live: [Option<HtmlElement>; 2],
    elements: BTreeMap<A11yId, HtmlElement>,
    live_els: BTreeMap<A11yId, HtmlElement>,
    events: EventQueue,
    focused: Rc<Cell<bool>>,
    _listeners: Vec<Closure<dyn FnMut(Event)>>,
    disabled: bool,
    logged_once: bool,
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
impl DomMirror {
    pub(crate) fn is_focused(&self) -> bool {
        self.focused.get()
    }
    pub(crate) fn take_events(&self) -> Vec<(A11yId, DomEvent)> {
        self.events.borrow_mut().drain(..).collect()
    }
    pub(crate) fn clear(&mut self) {
        let ops = self.mirror.clear();
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            let _ = self.apply_ops(&doc, ops);
        }
        self.focused.set(false);
    }
    pub(crate) fn update(&mut self, canvas: &HtmlCanvasElement, tree: &A11yTree, virt: [u16; 2]) {
        if self.disabled {
            return;
        }
        let res = (|| -> Result<(), JsValue> {
            let doc = web_sys::window()
                .and_then(|w| w.document())
                .ok_or("no doc")?;
            self.ensure_root(&doc, canvas)?;
            let r = canvas.get_bounding_client_rect();
            let ops = self
                .mirror
                .diff(tree, [r.left(), r.top(), r.width(), r.height()], virt);
            self.apply_ops(&doc, ops)
        })();
        if let Err(err) = res {
            self.fail(err);
        }
    }
    fn fail(&mut self, err: JsValue) {
        (self.disabled, self.live) = (true, [None, None]);
        self.focused.set(false);
        if let Some(root) = self.root.take() {
            root.remove();
        }
        self.elements.clear();
        self.live_els.clear();
        self._listeners.clear();
        if !std::mem::replace(&mut self.logged_once, true) {
            web_sys::console::warn_1(&JsValue::from_str(&format!(
                "linterna web screen-reader mirror disabled: {err:?}"
            )));
        }
    }
    fn ensure_root(&mut self, doc: &Document, canvas: &HtmlCanvasElement) -> Result<(), JsValue> {
        if self.root.is_some() {
            return Ok(());
        }
        let root: HtmlElement = doc.create_element("div")?.dyn_into()?;
        root.set_attribute("data-linterna-a11y", "mirror")?;
        root.style().set_css_text(
            "position:fixed;left:0;top:0;width:0;height:0;overflow:visible;pointer-events:none;opacity:0.001;",
        );
        for (i, (role, live)) in [("status", "polite"), ("alert", "assertive")]
            .iter()
            .enumerate()
        {
            let el: HtmlElement = doc.create_element("div")?.dyn_into()?;
            for (k, v) in [
                ("role", *role),
                ("aria-live", *live),
                ("aria-atomic", "true"),
            ] {
                el.set_attribute(k, v)?;
            }
            root.append_child(&el)?;
            self.live[i] = Some(el);
        }
        let host = canvas
            .parent_element()
            .or_else(|| doc.body().map(Into::into))
            .ok_or_else(|| JsValue::from_str("missing canvas parent"))?;
        host.append_child(&root)?;
        let root_node: Node = root.clone().into();
        for name in [
            "focusin",
            "focusout",
            "click",
            "contextmenu",
            "input",
            "keydown",
        ] {
            let (q, f, rn) = (
                Rc::clone(&self.events),
                Rc::clone(&self.focused),
                root_node.clone(),
            );
            let cb = Closure::<dyn FnMut(Event)>::wrap(Box::new(move |ev: Event| {
                handle_dom_event(name, &ev, &rn, &f, &q);
            }));
            root.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref())?;
            self._listeners.push(cb);
        }
        self.root = Some(root);
        Ok(())
    }
    fn apply_ops(&mut self, doc: &Document, ops: Vec<AriaOp>) -> Result<(), JsValue> {
        let Some(root) = self.root.clone() else {
            return Ok(());
        };
        for op in ops {
            match op {
                AriaOp::SetRootMeta { lang, dir } => {
                    root.set_attribute("lang", &lang)?;
                    root.set_attribute("dir", dir)?;
                }
                AriaOp::Create(spec) => {
                    let (tag, kind) = match spec.tag {
                        MirrorTag::Button => ("button", None),
                        MirrorTag::InputCheckbox => ("input", Some("checkbox")),
                        MirrorTag::InputRange => ("input", Some("range")),
                        MirrorTag::InputText => ("input", Some("text")),
                        MirrorTag::Div => ("div", None),
                    };
                    let el: HtmlElement = doc.create_element(tag)?.dyn_into()?;
                    if let Some(t) = kind {
                        el.set_attribute("type", t)?;
                    }
                    el.set_attribute("data-a11y-id", &spec.id.0.to_string())?;
                    apply_spec(&el, &spec)?;
                    let p = spec
                        .parent
                        .and_then(|id| self.elements.get(&id))
                        .unwrap_or(&root);
                    p.append_child(&el)?;
                    self.elements.insert(spec.id, el);
                }
                AriaOp::Update(spec) => {
                    if let Some(el) = self.elements.get(&spec.id) {
                        apply_spec(el, &spec)?;
                    }
                }
                AriaOp::Remove(id) => {
                    if let Some(el) = self.elements.remove(&id) {
                        el.remove();
                    }
                }
                AriaOp::Focus(id) => {
                    if let Some(el) = self.elements.get(&id) {
                        let _ = el.focus();
                    }
                }
                AriaOp::AddLive { region, id, text } => {
                    if let Some(host) = &self.live[usize::from(region == Politeness::Assertive)] {
                        let p: HtmlElement = doc.create_element("p")?.dyn_into()?;
                        p.set_text_content(Some(&text));
                        host.append_child(&p)?;
                        self.live_els.insert(id, p);
                    }
                }
                AriaOp::RemoveLive { id, .. } => {
                    if let Some(el) = self.live_els.remove(&id) {
                        el.remove();
                    }
                }
            }
        }
        Ok(())
    }
}

fn handle_dom_event(name: &str, ev: &Event, root: &Node, focused: &Cell<bool>, q: &EventQueue) {
    if name == "focusout" {
        let inside = ev
            .dyn_ref::<FocusEvent>()
            .and_then(FocusEvent::related_target)
            .and_then(|t| t.dyn_into::<Node>().ok())
            .is_some_and(|n| root.contains(Some(&n)));
        if !inside {
            focused.set(false);
        }
        return;
    }
    if name == "focusin" {
        focused.set(true);
    }
    let Some(id) = ev
        .target()
        .and_then(|t| t.dyn_into::<Element>().ok())
        .and_then(|e| e.get_attribute("data-a11y-id"))
        .and_then(|s| s.parse::<u64>().ok())
        .map(A11yId)
    else {
        return;
    };
    if let Some(dom_ev) = ev_payload(name, ev) {
        q.borrow_mut().push((id, dom_ev));
    }
}

fn ev_payload(name: &str, ev: &Event) -> Option<DomEvent> {
    Some(match name {
        "focusin" => DomEvent::Focus,
        "click" => DomEvent::Click,
        "contextmenu" => {
            ev.prevent_default();
            DomEvent::ContextMenu
        }
        "input" => {
            let composing = ev
                .dyn_ref::<InputEvent>()
                .is_some_and(InputEvent::is_composing);
            let inp = ev.target()?.dyn_into::<HtmlInputElement>().ok()?;
            match inp.type_().as_str() {
                "checkbox" => DomEvent::CheckboxChange {
                    checked: inp.checked(),
                },
                "range" => DomEvent::RangeChange {
                    value: inp.value_as_number(),
                },
                _ => DomEvent::Input {
                    text: inp.value(),
                    composing,
                },
            }
        }
        "keydown" => {
            let ke = ev.dyn_ref::<KeyboardEvent>()?;
            let key = match ke.key().as_str() {
                "Enter" => "Enter",
                " " => "Space",
                "Escape" => "Escape",
                "ArrowUp" => "ArrowUp",
                "ArrowDown" => "ArrowDown",
                "ArrowLeft" => "ArrowLeft",
                "ArrowRight" => "ArrowRight",
                _ => return None,
            };
            DomEvent::Key {
                key,
                composing: ke.is_composing(),
            }
        }
        _ => return None,
    })
}

fn apply_spec(el: &HtmlElement, spec: &MirrorSpec) -> Result<(), JsValue> {
    if let Some(role) = spec.role {
        el.set_attribute("role", role)?;
    }
    if spec.tag == MirrorTag::Button || (spec.tag == MirrorTag::Div && !spec.text.is_empty()) {
        el.set_text_content(Some(&spec.text));
    }
    for (k, v) in &spec.attrs {
        el.set_attribute(k, v)?;
    }
    if let Some([x, y, w, h]) = spec.rect {
        el.style().set_css_text(&format!("position:fixed;left:{x}px;top:{y}px;width:{w}px;height:{h}px;pointer-events:none;opacity:0.001;"));
    }
    Ok(())
}
