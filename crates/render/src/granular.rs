//! Optional GPU presentation effect. Never feed the unordered contact solve back into ticks.
const DIRECT: &str = "
fn pose(p:vec3f,kind:f32)->vec3f{return p;}
fn arrive(s:Parcel)->f32{return s.rest.w;}
fn span_for(s:Parcel,i:u32)->f32{return 0.75;}
fn route_for(s:Parcel,i:u32,f:f32,end:vec3f)->vec3f{return end;}
fn radius_for(s:Site)->f32{return u.style.x;}
";

/// Assemble a trusted application field or the straight-line, stationary target field.
/// Custom WGSL supplies all five DIRECT functions. No user asset code is executed.
pub fn solver(field: Option<&str>) -> String {
    [include_str!("grain_solver.wgsl"), field.unwrap_or(DIRECT)].join("\n")
}

/// Solver with loose and bound Gaussian splats, self-shadow and opaque composite.
pub fn shader(field: Option<&str>) -> String {
    solver(field) + "\n" + include_str!("grain_splat.wgsl")
}
