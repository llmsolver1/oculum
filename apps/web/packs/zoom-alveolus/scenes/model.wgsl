// The same respiratory phase expands the periphery and stretches the septum.
fn inspiration()->f32 {return 0.5-0.5*cos(1.39626*T());}

fn lobule(q:vec3f)->vec2f {
    let p=q/vec3f(1.+0.045*inspiration(),1.+0.06*inspiration(),1.+0.04*inspiration());
    // Expose a bronchiole beside a pulmonary arterial twig. Vein at the margin.
    let hub=vec3f(0.,0.17,0.12);
    let axis=sd_cone_cap(p,hub,vec3f(0.,1.24,0.12),0.071,0.093);
    var o=vec2f(max(abs(axis)-0.02,p.y-1.),1.);
    let offset=vec3f(0.136,0.,-0.034);
    o=U2(o,vec2f(sd_cone_cap(p-offset,hub,vec3f(0.,1.,0.12),0.049,0.058),2.));
    let v=vec3f(-0.88,-0.23,0.16);
    let vein=sd_cone_cap(p,v,vec3f(-0.53,0.79,0.01),0.045,0.057);
    o=U2(o,vec2f(min(vein,sd_cone_cap(p,v,vec3f(-0.62,-0.81,0.13),0.045,0.024)),3.));
    var tissue=3.;
    for(var i=cz();i<7;i++){
        let k=f32(i);
        let az=2.4*k;
        let c=vec3f(0.57*cos(az),0.015-0.114*k,0.44*sin(az)-0.18);
        let fork=mix(hub,c,0.53)+vec3f(0.,0.06,0.13);
        let stem=sd_cone_cap(p,hub,fork,0.06,0.038);
        let twig=sd_cone_cap(p,fork,c,0.038,0.023);
        o=U2(o,vec2f(min(stem,twig),1.));
        let shift=vec3f(0.048*cos(az),-0.049,0.051);
        let artery=sd_cone_cap(p,hub+offset,fork+shift,0.036,0.022);
        o=U2(o,vec2f(min(artery,sd_cone_cap(p,fork+shift,c+shift,0.022,0.016)),2.));
        tissue=min(tissue,length((p-c)*vec3f(1.,0.89,1.04))-0.317);
    }
    // Scalloped acinar envelopes; texture suggests finer air spaces.
    if(abs(tissue)<0.14){
        let g=p*9.;
        let a=g-round(g);
        let b=g-0.5-round(g-0.5);
        tissue+=0.073*(min(dot(a,a),dot(b,b))-0.18);
    }
    o=U2(o,vec2f(tissue*0.58,4.));
    o.x*=0.91;
    return o;
}

// Open the sac across its equator. Satellite air spaces share openings
// with the central cavity; a vascular mesh follows the exposed septa.
fn airspace(q:vec3f)->vec2f {
    let p=q/(1.+0.069*inspiration());
    let a=atan2(p.y,p.x+0.00001);
    let k=round(a/0.8975979);
    let xy=rot(-k*0.8975979)*p.xy;
    let pocket=length(vec3f(xy.x-0.759,xy.y,p.z+0.19))-0.334;
    let bowl=length(p)-0.694+0.026*sin(5.*p.x)*cos(6.*p.y);
    let d=smin(bowl,pocket,0.055);
    let plane=p.z-0.074+0.126*p.y;
    var o=vec2f(max(plane,abs(d-0.028)-0.038),select(5.,6.,pocket<bowl));
    // Two families of curved vessels. Use multiple projections to avoid
    // stretching the network near the sides of the bowl.
    let u=p.x+0.32*p.z+0.021*sin(14.*p.y+4.*p.z);
    let v=p.y-0.43*p.z+0.024*sin(15.*p.x-3.*p.z);
    let uv=vec2f(u,v);
    let grid=abs(uv-0.152*round(uv/0.152));
    let cap=length(vec2f(d+0.012,smin(grid.x,grid.y,0.03)))-0.019;
    o=U2(o,vec2f(max(cap,plane-0.002)*0.68,7.));
    // Cuboidal type II cells at the turns of the septa.
    let cell=vec3f(xy.x-0.608,xy.y-0.093,p.z+0.413);
    o=U2(o,vec2f(sd_box(cell,vec3f(0.086,0.079,0.083),0.058),8.));
    o=U2(o,vec2f(length(cell-vec3f(-0.042,0.,0.061))-0.048,9.));
    // Irregular macrophage on the luminal surface.
    let m=p-vec3f(-0.26,-0.21,-0.465);
    var phag=length(m)-0.123;
    if(length(m)<0.27){
        phag+=0.012*sin(47.*m.x)*cos(38.*m.y)*sin(41.*m.z);
        phag=smin(phag,sd_cap(m,vec3f(0.),vec3f(-0.124,0.092,-0.029),0.049),0.045);
    }
    o=U2(o,vec2f(phag,10.));
    o.x*=0.81;
    return o;
}

fn barrier(q:vec3f)->vec2f {
    let p=vec3f(q.x/(1.+0.04*inspiration()),q.y-0.048*sin(3.1*q.x+0.8*inspiration()),q.z);
    let edge=abs(p.x)-1.12;
    let yz=p.yz-vec2f(-0.13,0.);
    let r=length(yz);
    // Cut through the roof as well as the floor to expose all four layers.
    let cut=p.z-0.026-0.12*p.y;
    let wall=max(cut,abs(r-0.473)-0.039);
    var o=vec2f(wall,11.);
    let lamina=max(cut,abs(r-0.534)-0.022);
    o=U2(o,vec2f(lamina,12.));
    let ep=max(cut,abs(r-0.592)-0.036);
    o=U2(o,vec2f(ep,13.));
    let film=max(cut,abs(r-0.639)-0.011);
    o=U2(o,vec2f(film,14.));
    let bulge=p-vec3f(-0.72,0.48,0.02);
    let dome=sd_ell(bulge,vec3f(0.296,0.133,0.224));
    o=U2(o,vec2f(dome,13.));
    o=U2(o,vec2f(sd_ell(bulge-vec3f(0.,0.026,0.147),vec3f(0.175,0.081,0.089)),9.));
    let nuc=p-vec3f(0.55,-0.561,0.008);
    o=U2(o,vec2f(sd_ell(nuc,vec3f(0.22,0.082,0.1)),9.));
    // Advect discs through the open channel, with a small pulsatile component.
    let time=T();
    let travel=p.x-0.36*time-0.013*sin(6.7*time);
    let x=travel-0.865*round(travel/0.865);
    let tilted=rot(0.33+0.16*sin(3.*p.x+time))*vec2f(x,yz.x);
    let disc=vec3f(tilted.x,rot(0.81+0.25*sin(2.*p.x))*vec2f(tilted.y,yz.y));
    o=U2(o,vec2f(sd_rbc(disc,0.369),15.));
    o.x=max(edge,o.x)*0.78;
    return o;
}
fn sdf(p:vec3f,scene:i32)->vec2f {
    switch scene {
        case 0: {return lobule(p);}
        case 1: {return airspace(p);}
        default: {return barrier(p);}
    }
}
fn tint(scene:i32)->vec3f {
    return select(vec3f(0.065,0.031,0.046),vec3f(0.025,0.051,0.072),scene==2);
}
fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let g=fbm(p*13.);
    let grain=0.76+0.43*g;
    switch id {
        case 1:{return matb(vec3f(0.95,0.74,0.52)*grain,0.62,0.69,0.2,21.);}
        case 2:{return mat(vec3f(0.14,0.31,0.57)*grain,0.75,0.46);}
        case 3:{return mat(vec3f(0.69,0.083,0.066)*grain,0.79,0.51);}
        case 4:{
            let pores=smoothstep(0.43,0.72,fbm(p*58.));
            return matb(mix(vec3f(0.76,0.305,0.26),vec3f(0.36,0.068,0.057),pores)*grain,0.39,0.78,0.41,31.);
        }
        case 5,6:{return matb(select(vec3f(0.96,0.56,0.46),vec3f(0.85,0.392,0.33),id==6)*grain,0.81,0.82,0.19,19.);}
        case 7:{return mat(mix(vec3f(0.31,0.038,0.105),vec3f(0.75,0.071,0.047),smoothstep(-0.68,0.48,p.x)),0.85,0.68);}
        case 8:{return matb(vec3f(0.89,0.69,0.39)*grain,0.67,0.62,0.31,31.);}
        case 9:{return mat(vec3f(0.28,0.144,0.39)*grain,0.55,0.54);}
        case 10:{return matb(vec3f(0.67,0.48,0.26)*grain,0.51,0.64,0.44,33.);}
        case 11:{return mat(vec3f(0.73,0.29,0.305)*grain,0.71,0.73);}
        case 12:{return matb(vec3f(0.98,0.79,0.52)*grain,0.32,0.56,0.32,22.);}
        case 13:{return mat(vec3f(0.69,0.44,0.56)*grain,0.67,0.76);}
        case 14:{return matb(vec3f(0.48,0.83,0.82),0.98,0.41,0.04,7.);}
        default:{return matb(vec3f(0.78,0.028,0.017)*grain,0.79,0.64,0.11,21.);}
    }
}
