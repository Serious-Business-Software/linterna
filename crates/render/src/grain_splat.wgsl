fn sun(p:vec3f)->vec2i{return vec2i((p.xz+vec2f(-1.1,0.72)*(p.y-u.physics.y+0.009))*61.+vec2f(291.,205.));}
fn hill(c:vec2i)->f32{
 var z=0.;
 for(var k=0;k<9;k++){
 let ij=clamp(c+vec2i(k%3-1,k/3-1),vec2i(0),vec2i(511));
 z+=f32(atomicLoad(&shadows[262144u+u32(ij.x+512*ij.y)]));
 }
 return z/90000.;
}
fn shadowAt(p:vec3f)->f32{
 let c=sun(p);var s=0.;
 for(var k=0;k<9;k++){
 let ij=clamp(c+vec2i(k%3-1,k/3-1),vec2i(0),vec2i(511));
 let z=f32(atomicLoad(&shadows[u32(ij.x+512*ij.y)]))*0.0001;
 s+=smoothstep(0.045,0.21,z-p.y);
 }
 return s/9.;
}
@compute @workgroup_size(128)
fn shadow_map(@builtin(global_invocation_id) id:vec3u){
 if id.x>=u32(u.dims.z){return;}
 let p=state[id.x].p.xyz;let c=sun(p);
 for(var k=0;k<9;k++){
 let ij=clamp(c+vec2i(k%3-1,k/3-1),vec2i(0),vec2i(511));
 atomicMax(&shadows[u32(ij.x+512*ij.y)],u32(p.y*10000.));
 let xy=clamp(vec2i(p.xz*86.+256.)+vec2i(k%3-1,k/3-1),vec2i(0),vec2i(511));
 atomicMax(&shadows[262144u+u32(xy.x+512*xy.y)],u32(p.y*10000.));
 }
}
fn basis()->mat3x3f{
 let f=normalize(u.aim.xyz-u.eye.xyz);let r=normalize(cross(f,vec3f(0.,1.,0.)));
 return mat3x3f(r,cross(r,f),f);
}
fn splat(p:vec3f,n:vec3f,size:f32,r:f32){
 let m=basis();let q=transpose(m)*(p-u.eye.xyz);
 if q.z<0.1{return;}
 let scale=0.5*u.dims.y/tan(u.aim.w*0.5)/q.z;
 let uv=u.dims.xy*0.5+q.xy*vec2f(1.,-1.)*scale;
 let radius=clamp(size*scale,0.52,3.4);
 if any(uv<vec2f(-8.))||any(uv>u.dims.xy+8.){return;}
 let v=normalize(u.eye.xyz-p);
 let light=normalize(vec3f(1.1,1.,-0.72));
 let rim=pow(1.-abs(dot(v,n)),3.)*max(0.,dot(n,normalize(vec3f(0.8,0.6,0.6))));
 let value=(0.295+0.65*max(0.,dot(n,light))+0.077*n.y+0.78*rim+0.16*max(0.,dot(n,vec3f(-0.7,0.,-0.7))))*(1.-0.43*shadowAt(p))*(0.84+0.31*r);
 let peak=(39.-q.z)*1650.;
 let lo=max(vec2i(0),vec2i(uv-1.7*radius));
 let hi=min(vec2i(u.dims.xy)-vec2i(1),vec2i(uv+1.7*radius));
 for(var y=lo.y;y<=hi.y;y++){for(var x=lo.x;x<=hi.x;x++){
 let e=(vec2f(f32(x),f32(y))+0.5-uv)/radius;
 let fall=exp(-0.5*dot(e,e));
 if fall<0.24{continue;}
 let depth=u32(max(1.,peak+18.*log(fall)));
 let shade=u32(clamp(value*(0.91+0.09*fall)*31000.,0.,65535.));
 atomicMax(&screen[u32(y)*u32(u.dims.x)+u32(x)],(depth<<16u)|(shade&65520u)|u32(15.*smoothstep(u.physics.y-0.009,u.physics.y+0.069,p.y)));
 }}
}
@compute @workgroup_size(128)
fn loose(@builtin(global_invocation_id) id:vec3u){
 let i=id.x;if i>=u32(u.dims.z){return;}
 let a=state[i];let g=grip(a);
 if g>=0.999{return;}
 let isLoose=a.vel.w>0.&&u.eye.w>min(a.vel.w,arrive(a)-0.05);
 let nr=select(15u,2u,isLoose);
 let c=vec2i(a.p.xz*86.+256.);let ex=vec2i(4,0);let ez=vec2i(0,4);
 let slope=normalize(vec3f(hill(c-ex)-hill(c+ex),0.095,hill(c-ez)-hill(c+ez)));
 for(var j=0u;j<nr;j++){
 let k=(i*16u+j)*3u;
 let rnd=vec3f(hash(k),hash(k+1u),hash(k+2u))-0.5;
 let moving=smoothstep(0.24,1.8,length(a.vel.xyz));let off=rnd*select(0.022+0.045*moving,0.023,isLoose)-a.vel.xyz*0.013*hash(k+725u);
 let n=normalize(mix(slope,vec3f(0.,0.82,-0.32),0.68*moving)+(0.22+0.43*moving)*rnd);
 let p=a.p.xyz+off;
 let rad=select(0.00226-0.00119*moving,0.00106,isLoose);
 splat(p,n,rad*(1.-g),hash(k+1234u));
 }
}
@compute @workgroup_size(128)
fn surface(@builtin(global_invocation_id) id:vec3u){
 let i=id.x;if i>=u32(u.dims.w){return;}
 let s=sites[i];let a=state[bitcast<u32>(s.p.w)];
 let g=clamp(grip(a)+0.65*(hash(i+437u)-0.5),0.,1.);let blend=smoothstep(0.,1.,grip(a));if blend<=0.{return;}
 let jitter=vec3f(hash(i*3u+1u),hash(i*3u+2u),hash(i*3u+3u))-0.5;let p=pose(s.p.xyz,1.)+(1.-blend)*((a.p.xyz-pose(a.rest.xyz,1.))*(1.1-g)+0.044*jitter);
 let n=normalize(pose(s.p.xyz+s.n.xyz*0.005,1.)-pose(s.p.xyz-s.n.xyz*0.005,1.));
 if dot(n,u.eye.xyz-p)< -0.35{return;}
 let face=smoothstep(2.15,2.4,s.p.y)*(1.-smoothstep(0.67,0.85,abs(s.p.x)));
 let size=mix(0.00296,0.00152,face)*(0.88+0.24*s.n.w);
 splat(p+n*(s.n.w-0.5)*size,n,size*mix(g,1.,blend),hash(i));
}
@compute @workgroup_size(128)
fn finish(@builtin(global_invocation_id) id:vec3u){
 let i=id.x;let w=u32(u.dims.x);if i>=w*u32(u.dims.y){return;}
 let coord=vec2i(vec2u(i%w,i/w));
 let uv=(vec2f(coord)+0.5)/u.dims.xy;
 let ray=basis()*vec3f((uv*2.-1.)*vec2f(u.dims.x/u.dims.y,-1.)*tan(0.5*u.aim.w),1.);
 let floor=u.eye.xyz+ray*((u.physics.y-0.009-u.eye.y)/min(-0.01,ray.y));
 let bg=textureLoad(stage,coord,0).rgb;
 var col=pow(max(bg,vec3f(0.)),vec3f(0.455));col=mix(col,vec3f(dot(col,vec3f(0.3,0.52,0.18))),u.style.y);
 var bits=atomicLoad(&screen[i]);if bits==0u{var hit=0u;var value=0u;for(var j=0;j<9;j++){let xy=clamp(coord+vec2i(j%3-1,j/3-1),vec2i(0),vec2i(u.dims.xy)-vec2i(1));let b=atomicLoad(&screen[u32(xy.y)*w+u32(xy.x)]);if b>0u{hit++;value=max(value,b);}}if hit>=7u{bits=value;}}let z=bits>>16u;
 if z>0u{
 let k=f32(bits&65535u)/31000.;
 var occ=0.;
 for(var j=0u;j<12u;j++){
 let off=vec2i(vec2f(cos(2.4*f32(j)),sin(2.4*f32(j)))*(2.+f32(j)*1.6));
 let ix=clamp(coord+off,vec2i(0),vec2i(u.dims.xy)-vec2i(1));
 let near=atomicLoad(&screen[u32(ix.y)*w+u32(ix.x)])>>16u;
 let delta=f32(near)-f32(z);
 occ+=smoothstep(15.,125.,delta)*(1.-smoothstep(300.,970.,delta));
 }
 let coverage=f32(bits&15u)/15.;col=mix(col,u.tint.xyz*k*(1.-0.042*occ),coverage);
 }else if ray.y<0.{
 let reach=1.-smoothstep(2.8,5.5,length(floor.xz));
 col*=1.-u.tint.w*reach*(0.31*shadowAt(floor)+0.13*exp(-0.45*dot(floor.xz,floor.xz)));
 }
 let vign=1.-u.style.z*dot(uv-0.5,uv-0.5);
 textureStore(output,coord,vec4f(col*vign+u.style.w*(hash(i)-0.5),1.));
}
