// Peripheral nerve. Cross sections face +z; longitudinal fibres run along x.
fn fold_sector(p:vec2f,step:f32)->vec2f {
    let theta=atan2(p.y,select(p.x,0.000001,abs(p.x)+abs(p.y)<0.000001));
    return rot(-step*round(theta/step))*p;
}
fn impulse(x:f32)->f32 {
    let t=fract(T()*0.46+0.5);
    let d=x-3.54*(t-0.5);
    return exp(-12.*d*d);
}
fn transverse(p:vec3f)->vec2f {
    let q=vec3f(p.x-0.037*sin(2.7*p.z),p.y*1.081,p.z);
    let r=length(q.xy);
    let edge=max(abs(q.z)-0.427,r-0.938);
    var d=vec2f(edge,select(1.,2.,r>0.839));
    // Six peripheral bundles around a larger central bundle.
    let sector=fold_sector(rot(0.18)*q.xy,1.047198);
    let peripheral=length(sector-vec2f(0.556,0.))-0.233;
    let centre=r-0.289;
    let f=min(centre,peripheral);
    let cap=select(0.526,0.651,centre<peripheral);
    let end=max(q.z-cap,-q.z-0.443);
    d=U2(d,vec2f(max(abs(f+0.018)-0.021,end),3.));
    let core=max(f+0.035,end-0.006);
    d=U2(d,vec2f(core,4.));
    // Vasa nervorum in the tissue separating the fascicles.
    let v=length(sector-vec2f(0.41,0.236));
    let pulse=0.003*cos(T()*6.4-2.*q.z);
    d=U2(d,vec2f(max(abs(v-0.049-pulse)-0.014,abs(q.z)-0.535),5.));
    d.x*=0.86;
    return d;
}

// Staggered rows of fibres; choose the closer of the two rectangular grids.
fn fibre_xy(p:vec2f)->vec2f {
    let spacing=vec2f(0.221,0.3828);
    let a=p-spacing*round(p/spacing);
    let b=p-spacing*(round(p/spacing-0.5)+0.5);
    return select(a,b,dot(b,b)<dot(a,a));
}
fn bundle(p:vec3f)->vec2f {
    let q=vec3f(p.xy-vec2f(0.032*sin(3.*p.z),0.021*cos(4.*p.z)),p.z);
    let r=length(q.xy);
    let folds=0.004*sin(66.*r+0.81*q.z);
    var d=vec2f(max(abs(r-0.859)-0.079+folds,abs(q.z)-0.453),3.);
    d=U2(d,vec2f(max(r-0.787,abs(q.z)-0.416),6.));
    let local=fibre_xy(q.xy);
    let centre=q.xy-local;
    let variation=hash2(centre*9.+2.2);
    let radius=0.065+0.034*variation;
    let rho=length(local);
    let end=select(0.469+0.068*variation,0.771,length(centre)<0.01);
    let clipping=max(max(-q.z-0.472,q.z-end),r-0.778);
    d=U2(d,vec2f(max(abs(rho-radius*0.815)-radius*0.185,clipping),7.));
    d=U2(d,vec2f(max(rho-0.638*radius,clipping-0.012),8.));
    // Small unmyelinated axons in the interstices between larger profiles.
    let gap=fibre_xy(q.xy-vec2f(0.,0.128));
    d=U2(d,vec2f(max(length(gap)-0.019,max(abs(q.z)-0.449,r-0.767)),9.));
    d.x*=0.81;
    return d;
}

fn internode(p:vec3f)->vec2f {
    let q=p-vec3f(0.,0.052*cos(2.41*p.x),0.);
    let r=length(q.yz);
    let x=q.x;
    let back=-x-1.026;
    // A window reveals the axoplasm along one side.
    let cut=min(q.z-0.054,0.159-abs(q.y));
    let shaft=max(max(back,x-1.036),r-0.316);
    var d=vec2f(max(shaft,cut),8.);
    let membrane=max(abs(r-0.331)-0.016,max(back,x-1.03));
    d=U2(d,vec2f(max(membrane,cut+0.016),10.));
    let rail=vec2f(q.y-0.092*clamp(round(q.y/0.092),-1.,1.),q.z-0.094-0.012*sin(6.*x+q.y*10.));
    d=U2(d,vec2f(max(length(rail)-0.018,max(back,x-1.014)),11.));
    let t=x-0.41*T();
    let body=vec3f(t-0.738*round(t/0.738),q.y-0.044,q.z-0.135);
    d=U2(d,vec2f(max(sd_ell(body,vec3f(0.064,0.043,0.044)),max(back,x-1.)),12.));
    // Stepped myelin lamellae. Each sleeve ends a little before the one inside it.
    var steps=3.;
    for(var i=cz();i<6;i++){
        let radial=abs(r-0.37-0.044*f32(i))-0.0225;
        let edge=x-0.612+0.149*f32(i);
        steps=min(steps,smax(radial,edge,0.008));
    }
    d=U2(d,vec2f(max(steps,back),7.));
    let outer=max(abs(r-0.641)-0.03,max(back,x+0.256));
    d=U2(d,vec2f(outer,13.));
    let nucleus=sd_ell(q-vec3f(-0.642,0.525,0.394),vec3f(0.293,0.113,0.124));
    d=U2(d,vec2f(nucleus,14.));
    d.x*=0.85;
    return d;
}

fn node(p:vec3f)->vec2f {
    let r=length(p.yz);
    let x=abs(p.x);
    var d=vec2f(max(r-0.349,x-1.074),8.);
    d=U2(d,vec2f(max(abs(r-0.368)-0.02,x-1.067),10.));
    // At either paranode the successive wraps end in rounded cytoplasmic loops.
    let w=vec2f(x,r);
    let a=vec2f(0.234,0.433);
    let v=vec2f(0.082,0.053);
    let i=clamp(round(dot(w-a,v)/dot(v,v)),0.,5.);
    let foot=a+i*v;
    let loop_end=length(w-foot)-0.055;
    d=U2(d,vec2f(loop_end,15.));
    let myelin=max(max(0.394-r,r-0.739),max(x-1.057,(r-0.433)*0.84-(x-0.274)*0.54));
    d=U2(d,vec2f(myelin,7.));
    // Fine collar of membrane channels at the node.
    let u=fold_sector(p.yz,0.3141593);
    let j=clamp(round(p.x/0.111),-1.,1.);
    let disk=length(vec2f(p.x-0.111*j,u.y));
    let pore=max(abs(disk-0.031)-0.014,abs(u.x-0.393)-0.045);
    return U2(d,vec2f(pore,16.));
}

// Membrane in section. Heads face the two aqueous compartments; paired
// hydrocarbon tails face inward. A quadrant of the channel is removed.
fn axolemma(p:vec3f)->vec2f {
    let a=abs(p.y);
    let r=length(p.xz);
    let j=clamp(round(p.xz/0.143),vec2f(-6.,-3.),vec2f(6.,3.));
    let local=p.xz-0.143*j;
    let lift=0.012*sin(3.*T()+j.x*2.+j.y);
    let head=length(vec3f(local,a-0.266-lift))-0.064;
    let clip=0.476-r;
    var d=vec2f(max(head,clip),17.);
    let tails=vec3f(abs(local.x),a,local.y);
    let rod=sd_cap(tails,vec3f(0.024,0.226,0.),vec3f(0.033,0.035,0.019),0.022);
    d=U2(d,vec2f(max(rod,clip),18.));
    let section=min(p.z-0.022,0.156-abs(p.x));
    let open=impulse(0.);
    let gate=0.036+0.067*open+0.19*smoothstep(0.16,0.49,a);
    let face=fold_sector(rot(0.785398)*p.xz,1.570796);
    let lobe=sd_ell(vec3f(face.x-0.259,p.y,face.y),vec3f(0.201,0.59,0.232));
    let wall=max(max(lobe,gate-r),section);
    d=U2(d,vec2f(wall*0.76,16.));
    let collar=max(abs(r-gate-0.021)-0.027,max(a-0.405,section));
    d=U2(d,vec2f(collar*0.77,19.));
    // One inward transit during the open interval, with time greatly slowed.
    let phase=fract(T()*0.46+0.5);
    let y=clamp((0.5-phase)*13.,-0.732,0.732);
    let ion=length(p-vec3f(0.,y,0.))-0.055;
    let extra=length(vec3f(abs(p.x)-0.315,p.y-0.707-0.042*sin(T()*3.+p.x*6.),p.z-0.152))-0.045;
    return U2(d,vec2f(min(ion,extra),20.));
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    let bound=length(p)-1.362;
    if bound>0.07 {return vec2f(bound,1.);}
    switch scene {
        case 0:{return transverse(p);}
        case 1:{return bundle(p);}
        case 2:{return internode(p);}
        case 3:{return node(p);}
        default:{return axolemma(p);}
    }
}

fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let q=select(p,p.zxy,scene<2);
    let grain=fbm(q*vec3f(3.,31.,31.)+0.54*sin(q.xxx*9.));
    let wash=0.77+0.41*fbm(18.*p);
    let wave=impulse(q.x);
    switch id {
        case 1,2:{
            let fibre=mix(vec3f(0.391,0.183,0.104),vec3f(0.963,0.679,0.423),grain);
            return matb(fibre*select(0.79,1.09,id==2),0.33,0.55,0.23,22.);
        }
        case 3,13:{return matb(mix(vec3f(0.416,0.266,0.142),vec3f(1.,0.803,0.493),grain),0.49,0.47,0.18,20.);}
        case 4:{
            let f=length(fibre_xy(4.5*p.xy));
            let colour=mix(vec3f(0.565,0.224,0.087),vec3f(0.986,0.839,0.554),smoothstep(0.025,0.058,f));
            return matb(colour*wash,0.44,0.51,0.24,29.);
        }
        case 5:{return mat(vec3f(0.69,0.049,0.032)*wash,0.56,0.47);}
        case 6:{return matb(vec3f(0.381,0.153,0.078)*wash,0.28,0.52,0.27,24.);}
        case 7:{
            let stripe=select(1.,0.91+0.09*cos(121.*length(p.yz)),scene>=2);
            return matb(vec3f(0.905,0.872,0.674)*wash*stripe,0.53,0.39,0.09,19.);
        }
        case 8,9:{return Mat(vec3f(0.875,0.326,0.049)*wash,0.47,0.47,0.17*wave,0.15,17.);}
        case 10:{return Mat(mix(vec3f(0.646,0.141,0.053),vec3f(1.,0.648,0.152),wave),0.57,0.42,0.27*wave,0.09,21.);}
        case 11,18:{return mat(vec3f(0.902,0.519,0.208)*wash,0.45,0.49);}
        case 12,20:{return Mat(vec3f(0.187,0.832,1.),0.54,0.36,0.32,0.,1.);}
        case 14:{return matb(vec3f(0.278,0.127,0.334)*wash,0.39,0.51,0.22,18.);}
        case 15:{return matb(vec3f(0.919,0.625,0.291)*wash,0.48,0.46,0.16,17.);}
        case 16:{
            let flash=impulse(0.);
            return Mat(mix(vec3f(0.063,0.369,0.398),vec3f(0.214,0.815,0.861),flash)*wash,0.48,0.43,0.18*flash,0.17,19.);
        }
        case 17:{return matb(vec3f(0.945,0.644,0.316)*wash,0.54,0.44,0.12,23.);}
        default:{return mat(vec3f(0.251,0.67,0.592)*wash,0.47,0.41);}
    }
}
fn tint(scene:i32)->vec3f {
    return select(vec3f(0.074,0.038,0.026),vec3f(0.015,0.045,0.064),scene>=2);
}
