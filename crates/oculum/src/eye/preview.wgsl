// Independent preview pipeline. The globe and cut planes are analytic;
// only Orbit needs a short march through the surrounding anatomy.
fn u(i:u32)->f32 {return rune_param(i);}
const OC_STAGE = vec3f(13.,16.,18.) / 255.;
fn sphere(o:vec3f,d:vec3f,r:f32)->f32{
    let b=dot(o,d);
    let h=b*b-dot(o,o)+r*r;
    return select(-1.0,-b-sqrt(max(0.0,h)),h>0.0);
}
fn strand(a:f32)->f32{
    return sin(a*93.+sin(31.*a))*0.45+sin(a*147.+0.7)*0.33+sin(a*43.)*0.22;
}
struct PreviewHit { color:vec3f, id:i32 }
fn orbit_hit(ro:vec3f,rd:vec3f,stop:f32)->PreviewHit {
    // Bound the open orbital pyramid before marching. Match oc_orbit_sd's
    // taper, nasal displacement and removed roof with a rounded section.
    let o=ro+vec3f(0.,0.,12.);
    let b=dot(o,rd);
    let h=b*b-dot(o,o)+36.*36.;
    var t=max(0.,-b-sqrt(max(h,0.)));
    let end=min(stop,-b+sqrt(max(h,0.)));
    for(var i=i32(min(u(0u),0.));i<36 && t<end;i++){
        let p=ro+t*rd;
        let k=clamp((7.-p.z)/39.,0.,1.);
        let c=mix(vec2f(1.,0.5),vec2f(-13.,0.7),k);
        let r=mix(vec2f(20.,17.5),vec2f(5.2,5.),k)+2.4*sin(k*3.14159)*(1.-k);
        let q=(p.xy-c)/r;
        let wall=(sqrt(length(q*q))-1.)*r.y;
        let rim=max(p.z-7.+0.5*max(p.x-2.,0.),-33.-p.z);
        let roof=p.y-c.y-0.3*r.y;
        let bone=max(abs(wall)-1.1,max(roof,rim));
        let g=p-vec3f(13.,10.,-0.5);
        let gland=(length(vec3f(0.5*g.x-0.85*g.y,0.85*g.x+0.5*g.y,g.z)/vec3f(9.,2.5,5.5))-1.)*2.5;
        let a=clamp(-p.z/32.,0.,1.);
        let rel=abs(p.xy-vec2f(-13.,0.7)*a);
        let band=max(abs(max(rel.x,rel.y)-mix(12.,2.,a))-1.,min(rel.x,rel.y)-mix(4.,1.,a));
        let muscle=max(band,max(p.z,-32.-p.z));
        let nerve=max(length(p.xy-vec2f(-3.5-10.*clamp((-p.z-11.)/21.,0.,1.),0.))-1.6,max(p.z+11.,-36.-p.z));
        let d=min(min(bone,gland),min(muscle,nerve));
        if(d<0.09){
            let light=0.65+0.26*k+0.14*q.y;
            if(d==gland){return PreviewHit(vec3f(0.91,0.56,0.43)*(0.9+0.09*sin(3.*p.x)*sin(3.*p.z)),30);}
            if(d==muscle){return PreviewHit(vec3f(0.85,0.26,0.21)*light,25);}
            if(d==nerve){return PreviewHit(vec3f(1.,0.88,0.61)*light,18);}
            let shade=select(light,1.,roof>0. || rim>0. || abs(wall)<1.);
            return PreviewHit(vec3f(0.94,0.85,0.71)*shade,29);
        }
        t+=0.68*d;
    }
    return PreviewHit(OC_STAGE,-1);
}
fn preview_hit(uv:vec2f)->PreviewHit {
    let q=vec2f((2.*uv.x-1.)*u(0u),1.-2.*uv.y);
    let dir=vec3f(sin(u(2u))*cos(u(3u)),sin(u(3u)),cos(u(2u))*cos(u(3u)));
    let ro=vec3f(u(5u),u(6u),u(7u))+u(4u)*dir;
    let right=normalize(cross(dir,vec3f(0,1,0)));
    let rd=normalize(-dir*u(8u)+q.x*right+q.y*cross(right,dir));
    var col=OC_STAGE;
    let key=normalize(vec3f(0.46,0.64,0.62));
    let t=sphere(ro,rd,11.86);
    let cut=vec3f(-0.6,-0.6,mix(13.4,-5.5,u(10u)));
    var depth=select(1e5,t,t>0.);
    var id=-1;
    if(t>0.){
        let p=ro+t*rd;
        let n=normalize(p);
        let a=atan2(p.y,p.x);
        let l=max(0.,dot(n,key));
        let light=0.56+0.41*l+0.08*n.y;
        col=vec3f(0.99,0.96,0.92)*light+vec3f(0.055,0.055,0.09);
        id=0;
        let lat=abs(fract(a*0.63662+0.5)-0.5);
        if(lat<0.205 && p.z<5.4) {
            let tendon=smoothstep(-1.3,3.8,p.z);
            col=mix(vec3f(0.81,0.29,0.21),vec3f(1.,0.97,0.91),tendon)
                *(light+0.044*strand(a));
            id=25;
        }
        if(u(10u)>0.0005 && all(p>cut)){
            // First remaining point after exiting the removed octant.
            let dt=select(vec3f(1e5),(cut-p)/min(rd,vec3f(-1e-6)),rd<vec3f(0.));
            let exit=min(dt.x,min(dt.y,dt.z));
            let face=p+rd*exit;
            let radius=length(face);
            let shade=select(0.72,0.98,exit==dt.z);
            depth=t+exit;
            id=-1;
            col=OC_STAGE;
            if(radius<=11.86){
                id=12;
                col=vec3f(0.76,0.28,0.12)*(1.-0.035*radius);
                if(radius>11.1){id=16;col=vec3f(0.39,0.12,0.08);}
                if(radius>11.38){id=0;col=vec3f(0.97,0.94,0.88);}
                let rho=length(face.xy);
                if(face.z>4.6 && rho>5. && radius<11.38){
                    id=8;col=vec3f(0.56,0.23,0.14)*(1.+0.17*sin(70.*atan2(face.y,face.x)));
                }
                if(length((face-vec3f(0.,0.,6.45))/vec3f(4.65,4.65,1.82+0.22*u(13u)))<1.){
                    id=7;col=vec3f(0.84,0.91,0.94);
                }
                if(abs(face.z-9.22)<0.17 && rho>u(12u) && rho<5.74){id=5;col=vec3f(0.74,0.47,0.24);}
                col*=shade;
            }
        }
    }
    let center=vec3f(0.,0.,5.03);
    let tc=sphere(ro-center,rd,7.8);
    let cp=ro+tc*rd;
    if(tc>0. && cp.z>9.6 && length(cp.xy)<6.18 && tc<depth && !(u(10u)>0.001 && all(cp>cut))){
        depth=tc;
        let n=normalize(cp-center);
        let ray=refract(rd,n,1./1.376);
        let ip=cp.xy+ray.xy*((9.22-cp.z)/min(ray.z,-0.001));
        let r=length(ip);
        let radial=clamp((r-u(12u))/max(0.1,5.75-u(12u)),0.,1.);
        let a=atan2(ip.y,ip.x);
        let fibers=strand(a+0.011*sin(4.*r+a*11.));
        let iris=mix(vec3f(0.39,0.21,0.09),vec3f(0.84,0.67,0.39),smoothstep(0.,0.42,radial))
            *(0.98+0.17*fibers+0.07*cos(radial*19.+fibers*3.));
        col=mix(vec3f(0.048,0.037,0.041),iris,smoothstep(u(12u)-0.04,u(12u)+0.04,r));
        col=mix(col,vec3f(0.19,0.16,0.15),smoothstep(5.05,5.78,r));
        let refl=reflect(rd,n);
        col+=vec3f(1.,0.97,0.91)*pow(max(0.,dot(refl,key)),130.)*0.86;
        col+=vec3f(0.36,0.46,0.56)*pow(1.-clamp(dot(n,-rd),0.,1.),3.);
        // The full model sees the lens through the pupil, and assigns the
        // grazing part of the clear dome to the cornea (oc_render).
        id=select(5,7,r<u(12u));
        if(smoothstep(4.4,6.10,length(cp.xy))>0.55 || r>5.74){id=1;}
    }
    if(u(35u)>0.5){
        let hit=orbit_hit(ro,rd,depth);
        if(hit.id>=0){id=hit.id;col=hit.color;}
    }
    if(id>=0 && id==i32(u(16u))){col=mix(col,vec3f(1.,0.79,0.26),0.32);}
    if(id>=0 && id==i32(u(15u))){col=mix(col,vec3f(0.14,0.74,0.70),0.30);}
    return PreviewHit(clamp(col,vec3f(0.),vec3f(1.)),id);
}
@fragment
fn fs_main(in:RuneShaderIn)->@location(0) vec4f {
    return rune_from_srgb(vec4f(preview_hit(in.uv).color,1.));
}
