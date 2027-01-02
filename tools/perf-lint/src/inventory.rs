//! Declaration inventory before macro expansion. Record private routines too.
use quote::ToTokens;
use serde_json::{Value, json};
use syn::{
    spanned::Spanned,
    visit::{self, Visit},
    *,
};

pub fn items(file: &File) -> Vec<Value> {
    let mut catalog = Catalog::default();
    catalog.visit_file(file);
    catalog.rows
}

#[derive(Default)]
struct Catalog {
    rows: Vec<Value>,
    scope: Vec<String>,
}

impl Catalog {
    fn add(
        &mut self,
        kind: &str,
        name: &impl ToTokens,
        vis: &Visibility,
        body: bool,
        item: &impl Spanned,
    ) {
        self.rows.push(json!({"kind":kind, "scope":self.scope.join("::"),
            "name":name.to_token_stream().to_string(), "visibility":vis.to_token_stream().to_string(),
            "body":body,"line":name.span().start().line,"end":item.span().end().line}));
    }
}

impl<'a> Visit<'a> for Catalog {
    fn visit_item(&mut self, i: &'a Item) {
        let depth = self.scope.len();
        match i {
            Item::Fn(v) => self.add("function", &v.sig.ident, &v.vis, true, i),
            Item::Mod(v) => {
                self.add("module", &v.ident, &v.vis, false, i);
                self.scope.push(v.ident.to_string());
            }
            Item::Trait(v) => {
                self.add("trait", &v.ident, &v.vis, false, i);
                self.scope.push(v.ident.to_string());
            }
            Item::Impl(v) => {
                let mut name = v.self_ty.to_token_stream().to_string();
                if let Some((_, path, _)) = &v.trait_ {
                    name = format!("<{name} as {}>", path.to_token_stream());
                }
                self.scope.push(name);
            }
            Item::Struct(v) => self.add("struct", &v.ident, &v.vis, false, i),
            Item::Union(v) => self.add("union", &v.ident, &v.vis, false, i),
            Item::Enum(v) => self.add("enum", &v.ident, &v.vis, false, i),
            Item::Type(v) => self.add("type", &v.ident, &v.vis, false, i),
            Item::Const(v) => self.add("const", &v.ident, &v.vis, false, i),
            Item::Static(v) => self.add("static", &v.ident, &v.vis, false, i),
            Item::Use(v) if !matches!(v.vis, Visibility::Inherited) => {
                self.add("re-export", &v.tree, &v.vis, false, i)
            }
            Item::Macro(v) => self.add("macro item", &v.mac.path, &Visibility::Inherited, false, i),
            _ => {}
        }
        visit::visit_item(self, i);
        self.scope.truncate(depth);
    }
    fn visit_impl_item_fn(&mut self, v: &'a ImplItemFn) {
        self.add("method", &v.sig.ident, &v.vis, true, v);
        visit::visit_impl_item_fn(self, v);
    }
    fn visit_trait_item_fn(&mut self, v: &'a TraitItemFn) {
        self.add(
            "trait method",
            &v.sig.ident,
            &Visibility::Inherited,
            v.default.is_some(),
            v,
        );
        visit::visit_trait_item_fn(self, v);
    }
    fn visit_foreign_item_fn(&mut self, v: &'a ForeignItemFn) {
        self.add("foreign function", &v.sig.ident, &v.vis, false, v);
        visit::visit_foreign_item_fn(self, v);
    }
    fn visit_trait_item_type(&mut self, v: &'a TraitItemType) {
        self.add(
            "associated type",
            &v.ident,
            &Visibility::Inherited,
            false,
            v,
        );
        visit::visit_trait_item_type(self, v);
    }
    fn visit_trait_item_const(&mut self, v: &'a TraitItemConst) {
        self.add(
            "associated const",
            &v.ident,
            &Visibility::Inherited,
            false,
            v,
        );
        visit::visit_trait_item_const(self, v);
    }
    fn visit_field(&mut self, v: &'a Field) {
        if let Some(id) = &v.ident {
            self.add("field", id, &v.vis, false, v);
        }
        visit::visit_field(self, v);
    }
    fn visit_variant(&mut self, v: &'a Variant) {
        self.add("variant", &v.ident, &Visibility::Inherited, false, v);
        visit::visit_variant(self, v);
    }
}
