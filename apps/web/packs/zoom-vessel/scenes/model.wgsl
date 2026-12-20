// A paired section, then a journey from a muscular artery to an erythrocyte.
fn beat(x:f32)->f32 {
    let c=cos(6.7*T()-1.6*x);
    return pow(0.5+0.5*c,4.);
}

// Short samples viewed along the lumina. The vein is compressed dorsoventrally.
fn pair_section(p:vec3f)->vec2f {
    let a=p+vec3f(0.507,0.,0.);
    let r=length(a.xy)-0.02*beat(p.z);
    let edge=abs(p.z)-0.647;
    var d=vec2f(smax(abs(r-0.387)-0.044,edge,0.017),1.);
    d=U2(d,vec2f(smax(abs(r-0.307)-0.037,edge-0.006,0.013),2.));
    d=U2(d,vec2f(smax(abs(r-0.259)-0.012,edge-0.011,0.009),3.));
    let v=p-vec3f(0.485,0.,0.);
    let u=vec2f(v.x,1.31*v.y+0.028*cos(7.*v.x+2.*p.z+T()));
    let radius=length(u);
    d=U2(d,vec2f(smax(abs(radius-0.452)-0.039,edge,0.018)*0.68,4.));
    d=U2(d,vec2f(max(abs(radius-0.409)-0.011,edge-0.008)*0.68,5.));
    // Paired pockets attached at the wall; free edges point toward +z.
    let base=sqrt(max(0.398*0.398-u.x*u.x,0.));
    let h=sat((p.z+0.32)/0.54);
    let cusp=base*(1.-0.68*h*h-0.07*h*sin(3.35*T()));
    let leaflet=max(abs(abs(u.y)-cusp)-0.012,max(abs(p.z+0.05)-0.27,abs(u.x)-0.365));
    d=U2(d,vec2f(leaflet*0.36,6.));
    return d;
}

// Coaxial sleeves with staggered ends, viewed from the open right end.
fn sleeve(x:f32,r:f32,outer:f32,inner:f32,stop:f32)->f32 {
    let radial=max(r-outer,inner-r);
    return smax(radial,max(x-stop,-0.945-x),0.012);
}
fn artery(p:vec3f)->vec2f {
    let r=length(p.yz)-0.022*beat(p.x);
    let x=p.x;
    let wave=0.009*cos(27.*x+3.*p.y);
    let bands=0.008*cos(60.*x+2.8*p.z);
    var d=vec2f(sleeve(x,r+wave*0.55,0.733,0.603,-0.259),1.);
    d=U2(d,vec2f(sleeve(x,r,0.609,0.577,-0.147),7.));
    d=U2(d,vec2f(sleeve(x,r+bands,0.584,0.409,0.385)*0.86,2.));
    let folds=0.01*cos(44.*p.y)*cos(39.*p.z);
    d=U2(d,vec2f(sleeve(x,r+folds,0.427,0.386,0.583)*0.8,8.));
    d=U2(d,vec2f(sleeve(x,r,0.396,0.362,0.941),3.));
    return d;
}

// The inner and outer Y surfaces are blended independently so the lumen
// remains open at the flow divider. Branch directions are unit vectors.
fn vessel_limb(p:vec3f,dir:vec2f,r:f32)->vec3f {
    let x=dot(p.xy,dir);
    let h=length(vec2f(dot(p.xy,vec2f(-dir.y,dir.x)),p.z));
    let tone=0.012*sin(1.7*T()+x*2.);
    let rho=h-r-tone;
    let ridge=0.011*cos(49.*x+4.*p.z);
    return vec3f(max(rho-ridge,-x),max(rho+0.077,-x),x);
}
fn arteriole(p:vec3f)->vec2f {
    let q=p+vec3f(0.141,0.,0.);
    let a=vessel_limb(q,vec2f(-1.,0.),0.263);
    let b=vessel_limb(q,vec2f(0.8,0.6),0.189);
    let c=vessel_limb(q,vec2f(0.866025,-0.5),0.21);
    let outer=smin(a.x,smin(b.x,c.x,0.068),0.084);
    let inner=smin(a.y,smin(b.y,c.y,0.064),0.08);
    let ends=max(a.z-0.865,max(b.z-1.128,c.z-1.161));
    let window=max(0.036-q.z,abs(q.x+0.386)-0.248);
    let muscle=max(max(outer,0.019-inner),max(ends, -window));
    let lining=max(abs(inner-0.009)-0.012,ends-0.037);
    return U2(vec2f(muscle*0.77,2.),vec2f(lining,3.));
}

fn exchange(p:vec3f)->vec2f {
    let q=p-vec3f(0.,0.117*cos(2.4*p.x),0.);
    let r=length(q.yz);
    let cut=max(abs(q.x)-1.025,min(q.z-0.035,0.219-abs(q.y)));
    var d=vec2f(max(abs(r-0.344)-0.022,cut),3.);
    d=U2(d,vec2f(max(abs(r-0.373)-0.009,cut),9.));
    let nucleus=sd_ell(q-vec3f(0.42,0.312,0.126),vec3f(0.229,0.081,0.102));
    d=U2(d,vec2f(nucleus,10.));
    let t=q.x-0.397*T();
    let j=round(t/0.55);
    let cell=rot(0.38+0.14*cos(3.*j+T()))*vec2f(t-0.55*j,q.y);
    d=U2(d,vec2f(max(sd_rbc(vec3f(cell.y,cell.x,q.z),0.29),abs(q.x)-1.037),11.));
    // Adjacent tissue, with tracers travelling in opposite directions.
    let i=clamp(round(q.x/0.406),-2.,2.);
    let tissue=vec3f(q.x-0.406*i,q.y+0.749,q.z+0.071);
    d=U2(d,vec2f(sd_ell(tissue,vec3f(0.213,0.168,0.255)),12.));
    let lane=clamp(round(q.x/0.157),-5.,5.);
    let outward=cos(3.141593*lane)>0.;
    let f=fract(T()*0.53+hash1(lane+9.));
    let y=mix(0.154,0.643,select(1.-f,f,outward));
    let bead=length(q-vec3f(lane*0.157,-y,0.232+0.038*sin(9.*y+lane)))-0.025;
    d=U2(d,vec2f(bead,select(14.,13.,outward)));
    d.x*=0.74;
    return d;
}

// Smooth biconcave profile. A sector is peeled away to show the interior.
fn erythrocyte(p:vec3f)->vec2f {
    let bend=0.036*sin(1.75*T())*(p.x*p.x-0.45*p.y*p.y);
    let q=vec3f(p.xy,p.z-bend);
    let r=length(q.xy);
    let u=clamp((r-0.68)/0.245,0.,1.);
    let z=0.102+0.151*smoothstep(0.,0.68,r);
    let profile=length(vec2f(max(r-0.68,0.),q.z))-z+0.006*u;
    let wedge=max(q.y-0.38*q.x,-q.x-0.22*q.y);
    let opening=max(wedge,-q.z+0.01);
    let skin=max(abs(profile)-0.012,-opening);
    let fill=max(profile+0.012,-opening-0.028);
    return vec2f(min(skin,fill)*0.87,select(16.,15.,skin<fill));
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    let bound=length(p)-1.365;
    if bound>0.065 {return vec2f(bound,1.);}
    switch scene {
        case 0:{return pair_section(p);}
        case 1:{return artery(p);}
        case 2:{return arteriole(p);}
        case 3:{return exchange(p);}
        default:{return erythrocyte(p);}
    }
}

fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let axial=select(p,p.zxy,scene==0);
    let fibres=fbm(axial*vec3f(3.,34.,34.)+0.71*sin(axial.xxx*8.));
    let speck=0.78+0.43*fbm(18.*p);
    switch id {
        case 1:{return matb(mix(vec3f(0.43,0.141,0.088),vec3f(1.,0.635,0.427),fibres),0.34,0.49,0.25,19.);}
        case 2:{
            let grain=fbm(axial*vec3f(43.,6.,6.));
            return matb(mix(vec3f(0.395,0.036,0.043),vec3f(0.963,0.214,0.12),grain),0.44,0.55,0.17,21.);
        }
        case 3:{return matb(vec3f(0.906,0.429,0.304)*speck,0.62,0.45,0.14,25.);}
        case 4:{return matb(mix(vec3f(0.094,0.17,0.31),vec3f(0.45,0.55,0.69),fibres),0.42,0.4,0.21,17.);}
        case 5,6:{return matb(select(vec3f(0.25,0.396,0.588),vec3f(0.548,0.737,0.847),id==6)*speck,0.59,0.49,0.1,23.);}
        case 7,8,9:{return matb(vec3f(0.99,0.675,0.252)*speck,0.39,0.46,0.17,25.);}
        case 10:{return mat(vec3f(0.274,0.085,0.249),0.45,0.5);}
        case 11,15:{
            let hue=mix(vec3f(0.368,0.008,0.015),vec3f(0.823,0.046,0.028),smoothstep(0.,0.83,length(p.xy)));
            return matb(hue*speck,0.57,0.51,0.085,26.);
        }
        case 12:{return matb(vec3f(0.421,0.203,0.244)*speck,0.33,0.56,0.22,17.);}
        case 13,14:{return Mat(select(vec3f(0.166,0.787,1.),vec3f(1.,0.655,0.138),id==13),0.52,0.33,0.36,0.,1.);}
        default:{return matb(vec3f(0.425,0.019,0.034)*speck,0.31,0.53,0.24,29.);}
    }
}
fn tint(scene:i32)->vec3f {
    return select(vec3f(0.066,0.02,0.035),vec3f(0.018,0.037,0.059),scene==0 || scene>=3);
}
