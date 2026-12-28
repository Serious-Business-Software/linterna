struct Params {eye:vec4f, aim:vec4f, dims:vec4f, q:array<vec4f,5>, physics:vec4f, tint:vec4f, style:vec4f}
struct Parcel {rest:vec4f, p:vec4f, vel:vec4f}
struct Site {p:vec4f,n:vec4f}
@group(0) @binding(0) var<uniform> u:Params;
@group(0) @binding(1) var<storage,read_write> state:array<Parcel>;
@group(0) @binding(2) var<storage,read_write> pred:array<Parcel>;
@group(0) @binding(3) var<storage,read_write> bins:array<atomic<u32>>;
@group(0) @binding(4) var<storage,read_write> links:array<u32>;
@group(0) @binding(5) var<storage,read> sites:array<Site>;
@group(0) @binding(6) var<storage,read_write> screen:array<atomic<u32>>;
@group(0) @binding(7) var<storage,read_write> shadows:array<atomic<u32>>;
@group(0) @binding(8) var<storage,read_write> stats:array<atomic<u32>>;
@group(0) @binding(9) var stage:texture_2d<f32>;
@group(0) @binding(10) var output:texture_storage_2d<rgba8unorm,write>;
fn hash(i:u32)->f32{
 var a=i*747796405u+2891336453u;
 a=((a>>((a>>28u)+4u))^a)*277803737u;
 return f32((a>>22u)^a)*2.3283064e-10;
}
fn cell(p:vec3f)->vec3i{return vec3i(floor(p*41.0));}
fn slot(c:vec3i)->u32{
 let i=bitcast<vec3u>(c);
 return ((i.x*73856093u)^(i.y*19349663u)^(i.z*83492791u))&1048575u;
}
fn grip(s:Parcel)->f32{
 let t=u.eye.w;
 return smoothstep(-0.28,0.18,t-arrive(s))*select(1.,0.,s.vel.w>0.);
}
const dt=1./150.;
@compute @workgroup_size(128)
fn predict(@builtin(global_invocation_id) id:vec3u){
 let i=id.x;if i>=u32(u.dims.z){return;}
 let s=state[i];let p=s.p.xyz;let t=u.eye.w;
 var v=s.vel.xyz;let d=s.rest.w;
 let deadline=arrive(s);
 let attached=s.vel.w==0.||t<s.vel.w;
 let g=grip(s);
 let span=span_for(s,i);
 let f=clamp(1.+(t-deadline)/max(span,0.1),0.,1.);
 let pull=smoothstep(0.,0.30,f)*select(0.,1.,attached);
 let end=pose(s.rest.xyz,1.);
 let aim=route_for(s,i,f,end);
 v.y-=u.physics.x*dt;
 let force=(aim-p)*150.-v*20.+vec3f(0.,u.physics.x,0.);
 v+=force*dt*pull;
 v*=min(1.,4.6/max(length(v),0.0001));
 var pos=mix(p+v*dt,end,g);
 pos.y=max(u.physics.y-0.001,pos.y);
 pred[i]=Parcel(s.rest,vec4f(pos,s.p.w),vec4f(v,s.vel.w));
 links[i]=atomicExchange(&bins[slot(cell(pos))],i+1u);
}
@compute @workgroup_size(128)
fn solve(@builtin(global_invocation_id) id:vec3u){
 let i=id.x;if i>=u32(u.dims.z){return;}
 let s=pred[i];let p=s.p.xyz;let v=s.vel.xyz;
 let g=grip(s);
 var x=p;var vel=v;
 if g<0.999{
 var corr=vec3f(0.);var dv=vec3f(0.);var hits=0u;var support=vec3f(0.);var supported=false;
 let c=cell(p);
 for(var k=0;k<27;k++){
 let b=c+vec3i(k%3-1,(k/3)%3-1,k/9-1);
 var node=atomicLoad(&bins[slot(b)]);
 for(var j=0u;node!=0u&&j<40u;j++){
 let ix=node-1u;node=links[ix];if ix==i{continue;}
 let q=pred[ix];if any(cell(q.p.xyz)!=b){continue;}let delta=p-q.p.xyz;
 let d2=dot(delta,delta);
 let diameter=0.018+0.0019*(s.p.w+q.p.w);
 if delta.y>0.006 && d2<diameter*diameter*1.42 && dot(q.vel.xyz,q.vel.xyz)<0.0625 {support+=delta;supported=true;}
 if d2>=diameter*diameter||d2<1e-12{continue;}
 let dist=sqrt(d2);let n=delta/dist;
 let rel=v-q.vel.xyz;let vn=dot(n,rel);let vt=rel-n*vn;
 let pen=diameter-dist;
 let impulse=max(0.,-1.12*vn+0.35*pen/dt);
 dv+=impulse*n-vt*min(1.,u.physics.z*impulse/max(length(vt),0.0001));
 corr+=n*pen;hits++;
 }
 }
 if hits>0u{
 let w=(1.-g)*min(0.62,1.55/f32(hits));
 x+=w*corr;vel+=w*dv;
 if (i&31u)==0u{atomicAdd(&stats[0],hits);}
 }
 if supported && support.y>0.87*length(support.xz) && length(v)<0.235 && g<0.001 && (u.eye.w<0.30 || u.eye.w>s.vel.w && s.vel.w>0. || u.eye.w<arrive(s)-span_for(s,i)) {x=state[i].p.xyz;vel=vec3f(0.);}
 if x.y<=u.physics.y{
 x.y=u.physics.y;let lateral=length(vel.xz);let friction=max(0.,1.-u.physics.w*abs(vel.y)/max(lateral,0.0001));
 vel=vec3f(vel.x*friction,max(0.,-vel.y*0.16),vel.z*friction);
 if (i&31u)==0u{atomicAdd(&stats[1],1u);}
 }
 }else{vel=vec3f(0.);}
 if any(abs(x)>vec3f(1e6))||any(x!=x){atomicAdd(&stats[2],1u);}
 state[i]=Parcel(s.rest,vec4f(x,s.p.w),vec4f(vel,s.vel.w));
}
