// Clinical teaching models. Distances are illustrative; no diagnostic scale.
fn optical_path(p: vec3f) -> vec2f {
    let r = length(p);
    var h = vec2f(max(max(r-0.932,0.816-r),max(p.z-0.015,-p.x-0.68)),select(4.,1.,r>0.878));
    let cornea = abs(length(p+vec3f(0.396,0.,0.))-0.635)-0.02;
    h=U2(h,vec2f(max(cornea,max(p.z-0.015,p.x+0.68)),1.));
    let lens=sd_ell(p+vec3f(0.51,0.,0.),vec3f(0.163,0.36,0.36));
    h=U2(h,vec2f(max(lens,p.z-0.009),2.));
    h=U2(h,vec2f(max(max(sd_cyl_x(p+vec3f(0.691,0.,0.),0.015,0.48),0.195-length(p.yz)),p.z-0.015),21.));
    let x=clamp(p.x,-1.16,0.816);
    let aperture=0.186-0.064*sat((x+1.031)/0.521);
    let gap=aperture*clamp((0.816-x)/1.326,0.,1.)/3.;
    let line=clamp(round(p.y/max(gap,0.001)),-3.,3.);
    let beam=length(vec3f(p.x-x,p.y-line*gap,p.z-0.034))-0.0044;
    return U2(h,vec2f(beam,3.));
}

// Disc is nasal, on the left of the upright right-eye fundus.
fn posterior_pole(p:vec3f,axons:bool)->vec2f {
    let q=p.xy;
    let z=p.z-0.115*dot(q,q);
    let base=sd_cyl_y(vec3f(q.x,z,q.y),0.045,1.025)*0.84;
    if (base>0.02) {return vec2f(base,4.);}
    let d=q-vec2f(-0.43,0.04);
    var id=select(4.,8.,length(q-vec2f(0.25,0.))<0.205);
    if(length(d*vec2f(1.13,0.92))<0.135){id=7.;}
    let u=clamp(d.x,0.,1.5);
    // The upper and lower arcades run past the fovea without meeting.
    // Branches taper towards the periphery, leaving the foveal centre clear.
    let sign_y=select(-1.,1.,d.y>=0.);
    let arch=(0.56+0.036*sign_y)*(1.-exp(-5.3*u))-0.103*u*u;
    let y=abs(d.y+0.038*sin(6.4*d.x)+0.012*sin(17.*d.x+d.y));
    let f=y-arch;
    if(axons && d.x>0. && abs(f)<0.092 && d.x<1.32 && id!=7.){id=21.;}
    let branch=abs(f-0.046*sin(8.*u));
    let adjacent=abs(f+0.066+0.052*sin(6.1*u));
    let nasal=abs(y+0.94*d.x+0.022*sin(d.y*11.));
    let twig=abs(f-0.046*sin(8.*u)-0.84*abs(u-0.53)+0.024*sin(15.*u));
    let radius=1.-0.53*u;
    let split=abs(f+0.066+0.052*sin(6.1*u)-0.73*abs(u-0.917));
    let macular=abs(f-0.046*sin(8.*u)+0.76*abs(u-0.43)+0.017*sin(21.*u));
    let nasal_fork=abs(y+1.94*d.x+0.18+0.023*sin(14.*d.y));
    if((d.x>0. && (adjacent<0.023*radius || split<0.009*radius)) || (d.x<0. && abs(nasal-0.074)<0.012)){id=6.;}
    if((d.x>0. && (branch<0.017*radius || twig<0.009*radius || (macular<0.006 && abs(u-0.43)<0.267)))
        || (d.x<0. && nasal<0.012) || (d.x< -0.17 && nasal_fork<0.009)){id=5.;}
    return vec2f(base,id);
}

fn field_chart(p:vec3f,arc:bool,example:bool)->vec2f {
    let base=sd_box(p,vec3f(1.024,0.945,0.04),0.033);
    if (base>0.02) {return vec2f(base,9.);}
    var q=p.xy;
    if (example) {
        if (p.y < -0.29) {
            let depth=p.y+0.642+0.04*cos(p.x*3.1);
            return vec2f(base,select(4.,16.,abs(depth-0.05)<0.038 && abs(p.x+0.35)<0.236));
        }
        q=(q-vec2f(0.,0.32))*1.55;
    }
    let d=q-vec2f(0.31,0.27);
    var id=select(9.,11.,length(q)<0.028);
    if(!arc && length(d*vec2f(1.,1.38))<0.093){id=10.;}
    if(arc) {
        let a=atan2(q.y,q.x+0.00001);
        let ring=length(q)-0.44-0.21*sin(T()*0.49)-0.042*abs(fract(a*3.82)-0.5)*2.;
        if(abs(a)<1.9 && abs(ring)<0.054){id=20.;}
    }
    return vec2f(base,id);
}

fn retinal_supply(p:vec3f,injury:bool)->vec2f {
    let u=vec3f(p.x,p.y+0.08*p.x*p.x,p.z);
    var h=vec2f(sd_box(u-vec3f(0.,0.368,0.),vec3f(0.96,0.189,0.36),0.036),4.);
    let path=0.076*sin(7.*u.x+1.1*u.z);
    h=U2(h,vec2f(length(vec2f(length(u.yz-vec2f(0.615+path,0.12))-0.026,max(abs(u.x)-0.93,0.)))-0.013,12.));
    let v=vec3f(u.x-clamp(round(u.x/0.119),-7.,7.)*0.119,u.y,u.z-clamp(round(u.z/0.127),-2.,2.)*0.127);
    let loss=select(0.,0.34*smoothstep(0.07,0.54,abs(p.x)),injury);
    let end=-0.566+loss;
    h=U2(h,vec2f(sd_cap(v,vec3f(0.,end,0.),vec3f(0.,0.135,0.),0.038),14.));
    h=U2(h,vec2f(sd_ell(v+vec3f(0.,0.034,0.),vec3f(0.056,0.1,0.052)),14.));
    let outer=sd_box(u+vec3f(0.,0.668,0.),vec3f(0.964,0.055,0.366),0.028);
    h=U2(h,vec2f(outer,13.));
    let c=vec3f(u.x,u.y+0.78+0.022*sin(u.x*14.+v.z),v.z);
    h=U2(h,vec2f(sd_cyl_x(c,0.931,0.049),13.));
    return vec2f(h.x*0.71,h.y);
}

fn arteriole(p:vec3f)->vec2f {
    let x=p.x;
    let q=vec3f(x,p.y-0.145-0.089*sin(3.*x),p.z);
    let narrowing=smoothstep(-0.65,0.95,sin(0.93*T()));
    let lumen=0.165-0.088*narrowing*exp(-7.*x*x);
    let wall=max(abs(length(q.yz)-lumen-0.036)-0.036,abs(x)-1.04);
    var h=vec2f(max(wall,min(q.z-0.013,0.875-abs(x))),5.);
    let along=x-0.30*T();
    let local=along-0.23*round(along/0.23);
    let b=rot(0.33*sin(8.*along))*vec2f(local,q.y);
    h=U2(h,vec2f(max(sd_rbc(vec3f(b.y,b.x,q.z),0.068),abs(x)-1.015),15.));
    let c=vec3f(p.x,p.y+0.48-0.116*sin(5.*x),p.z+0.11);
    let grid=vec3f(p.x,p.y+0.58+0.13*sin(5.*x),p.z-0.072);
    h=U2(h,vec2f(min(sd_cyl_x(c,1.04,0.045),sd_cyl_x(grid,1.04,0.036)),12.));
    return vec2f(0.61*h.x,h.y);
}

fn macula_scan(p:vec3f)->vec2f {
    let x=abs(p.x)-0.54;
    let y=p.y+0.115*exp(-20.*x*x);
    let base=sd_box(vec3f(x,p.y,p.z),vec3f(0.518,0.662,0.072),0.024);
    let centre=abs(x)<0.236;
    var id=4.;
    if(centre && p.x<0. && abs(y-0.124)<0.082){id=16.;}
    if(centre && p.x>0. && abs(y+0.122)<0.084){id=17.;}
    return vec2f(base,id);
}

fn vitreous_pull(p:vec3f)->vec2f {
    let amp=0.17+0.056*sin(1.7*T());
    let offset=p.x-0.18;
    let y=p.y-amp*exp(-37.*offset*offset);
    let u=vec3f(p.x,y+0.345-0.18*p.x*p.x,p.z);
    var h=vec2f(sd_box(u,vec3f(1.,0.092,0.44),0.027),4.);
    let detached=0.67*(1.-exp(-7.*offset*offset));
    let film=sd_box(u-vec3f(0.,0.135+detached,0.),vec3f(0.987,0.021,0.423),0.016);
    h=U2(h,vec2f(film,18.));
    let tether=sd_box(u-vec3f(0.18,0.103,0.),vec3f(0.1,0.046,0.38),0.033);
    h=U2(h,vec2f(tether,19.));
    return vec2f(h.x*0.43,h.y);
}

fn antibody_panel(p:vec3f)->vec2f {
    let side=sign(p.x);
    let q=vec3f(abs(p.x)-0.535,p.y+0.039*sin(T()+side),p.z);
    let arm=vec3f(abs(q.x),q.y,q.z);
    let stalk=sd_cap(q,vec3f(0.,-0.235,0.),vec3f(0.,0.134,0.),0.083);
    let fork=sd_cap(arm,vec3f(0.,0.115,0.),vec3f(0.263,0.546,0.),0.076);
    let plate=sd_box(vec3f(q.x,p.y+0.596,p.z),vec3f(0.442,0.091,0.35),0.072);
    return U2(vec2f(smin(stalk,fork,0.06),select(22.,23.,side>0.)),vec2f(plate,17.));
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    switch scene {
        case 0: {return optical_path(p);}
        case 1: {return posterior_pole(p,false);}
        case 2: {return field_chart(p,false,false);}
        case 3: {return retinal_supply(p,false);}
        case 4: {return arteriole(p);}
        case 5: {return macula_scan(p);}
        case 6: {return vitreous_pull(p);}
        case 7: {return field_chart(p,true,false);}
        case 8: {return posterior_pole(p,true);}
        case 9: {return retinal_supply(p,true);}
        case 10: {return antibody_panel(p);}
        default: {return field_chart(p,false,true);}
    }
}

fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let f=0.72+0.53*fbm(p*13.);
    if(scene==1 || scene==8) {
        let d=p.xy-vec2f(-0.43,0.04);
        let a=atan2(d.y,d.x+0.00001);
        let l=length(d);
        let striae=0.95+0.05*cos(106.*a+9.*l);
        let nerve=0.11*striae*exp(-2.2*l);
        let periphery=1.-0.38*smoothstep(0.42,1.05,length(p.xy));
        if(id==4){
            let speckle=0.73+0.53*fbm(p*51.);
            return matb((vec3f(0.679,0.181,0.061)*speckle*f+nerve)*periphery,0.3,0.43,0.12,35.);
        }
        if(id==7){
            let cup=1.-smoothstep(0.028,0.084,length(d*vec2f(1.2,0.85)));
            return matb(mix(vec3f(0.955,0.544,0.278),vec3f(1.,0.92,0.68),cup)*f,0.42,0.5,0.17,37.);
        }
        if(id==5 || id==6){
            let flow=0.17*smoothstep(0.83,1.,cos(l*19.+select(-1.,1.,id==6)*T()*3.));
            let blood=select(vec3f(0.216,0.032,0.031),vec3f(0.519,0.072,0.032),id==5);
            return Mat(blood*periphery,0.49,0.37,flow,0.14,38.);
        }
    }
    if(scene==2 || scene==7 || (scene==11 && p.y>=-0.29)){
        var q=p.xy;
        if(scene==11){q=(q-vec2f(0.,0.32))*1.55;}
        let gap=abs(fract(q*7.+0.5)-0.5);
        let grid=1.-smoothstep(0.016,0.048,min(gap.x,gap.y));
        if(id==10){return mat(vec3f(0.021,0.017,0.023),0.1,0.1);}
        if(id==11){return Mat(vec3f(1.,0.27,0.07),0.1,0.,0.45,0.,1.);}
        if(id==20){return Mat(vec3f(0.86,0.69,0.25),0.1,0.,0.18,0.,1.);}
        return Mat(mix(vec3f(0.37,0.39,0.39),vec3f(0.72,0.75,0.72),grid),0.01,0.2,0.24,0.,1.);
    }
    if(scene==5 || scene==11) {
        let x=abs(p.x)-0.54;
        let y=select(p.y+0.115*exp(-20.*x*x),p.y+0.642+0.04*cos(p.x*3.1),scene==11);
        let band=abs(y+0.29);
        var v=0.055;
        if(y<0.4 && y> -0.42){v=0.31+0.14*cos(29.*y)+0.065*cos(61.*y);}
        v+=0.41*exp(-2600.*(y+0.38)*(y+0.38));
        if(scene!=5 || p.x<0. || abs(x)>0.236){v+=0.48*exp(-4200.*band*band);}
        if(id==16 || id==17){v=0.84;}
        v*=0.71+0.56*noise3(p*145.);
        return Mat(vec3f(v*0.93,v,v*1.04),0.02,0.15,0.22,0.,1.);
    }
    if(id==1){return matb(vec3f(0.86,0.74,0.6)*f,0.51,0.6,0.21,17.);}
    if(id==2){return mat(vec3f(0.63,0.76,0.81),0.87,0.56);}
    if(id==3){return Mat(vec3f(1.,0.69,0.26),0.2,0.2,0.55+0.21*cos(14.*p.x-4.*T()),0.,1.);}
    if(id==5){return matb(vec3f(0.61,0.115,0.063)*f,0.6,0.44,0.24,26.);}
    if(id==6){return mat(vec3f(0.235,0.039,0.052),0.47,0.3);}
    if(id==7){return matb(vec3f(0.99,0.72,0.42)*f,0.37,0.5,0.14,36.);}
    if(id==8){return mat(mix(vec3f(0.25,0.044,0.025),vec3f(0.68,0.2,0.045),smoothstep(0.01,0.19,length(p.xy-vec2f(0.25,0.)))),0.31,0.46);}
    if(id==12){return matb(vec3f(0.74,0.183,0.107)*f,0.63,0.58,0.14,34.);}
    if(id==13){return matb(vec3f(0.398,0.093,0.06)*f,0.49,0.36,0.49,26.);}
    if(id==14){return matb(vec3f(0.29,0.58,0.485)*(0.87+0.13*cos(p.y*220.)),0.58,0.46,0.12,28.);}
    if(id==15){return mat(vec3f(0.8,0.038,0.023),0.8,0.44);}
    if(id==18){return mat(vec3f(0.485,0.705,0.729)*f,0.9,0.6);}
    if(id==19){return mat(vec3f(1.,0.563,0.22),0.6,0.47);}
    if(id==21){return mat(vec3f(0.97,0.69,0.31)*f,0.39,0.52);}
    if(id==22 || id==23){return matb(vec3f(0.297,0.683,0.683)*f,0.47,0.42,0.33,26.);}
    if(id==17){return mat(vec3f(0.46,0.265,0.56),0.25,0.3);}
    return matb(vec3f(0.72,0.225,0.076)*f,0.44,0.5,0.24,32.);
}
fn tint(scene:i32)->vec3f {return vec3f(0.035,0.018,0.026);}
